#!/usr/bin/env python3
"""Build Nuvio RS with Docker. Works on Windows, Linux and macOS.

    python build.py images     the build tools, once (takes a while)
    python build.py helpers    ps5-streambuf.elf and ps5-usenet.elf
    python build.py app        eboot.bin and libc.prx
    python build.py test       tests on the PC, and pictures of every screen in previews/
    python build.py all        everything above

The finished app is the folder pkg/PPSA98787.
"""
# SPDX-License-Identifier: GPL-3.0-or-later
import os
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.abspath(__file__))
ASSETS = os.path.join(ROOT, "pkg", "PPSA98787", "assets")
BUILDER, FFMPEG = "nuvio-rs-builder:latest", "nuvio-rs-ffmpeg:subs"


def run(*cmd, log=None):
    print("+", " ".join(cmd))
    if subprocess.call(cmd, cwd=ROOT):
        if log and os.path.exists(os.path.join(ROOT, log)):
            print("".join(open(os.path.join(ROOT, log), encoding="utf-8", errors="replace").readlines()[-30:]))
        sys.exit("failed" + (", see " + log if log else ""))


def docker(folder, image, script, log=None):
    run("docker", "run", "--rm", "-v", "%s:/work" % os.path.join(ROOT, folder), image, "bash", "-lc", script, log=log)


def images():
    run("docker", "build", "-t", BUILDER, "-f", "Dockerfile", ".")
    run("docker", "build", "-t", "nuvio-rs-ffmpeg:latest", "-f", "pkg/Dockerfile.ffmpeg", "pkg")
    run("docker", "build", "-t", FFMPEG, "-f", "pkg/Dockerfile.audio", "pkg")


def helpers():
    for name in ("streambuf", "usenet"):  # built into the helpers
        shutil.copyfile(os.path.join(ASSETS, "cacert.pem"), os.path.join(ROOT, name, "cacert.pem"))
    docker("streambuf", BUILDER, "bash /work/build.sh", "streambuf/build.log")
    docker("usenet", BUILDER, "bash /work/build.sh", "usenet/build.log")
    for name in ("streambuf", "usenet"):
        shutil.copyfile(os.path.join(ROOT, name, "ps5-%s.elf" % name), os.path.join(ASSETS, "ps5-%s.elf" % name))


def key():
    """Signing in needs the public key of the Nuvio app; see docs/BUILDING.md."""
    path = os.path.join(ROOT, "src", "nuvio_public_key.txt")
    if not os.path.exists(path):
        open(path, "w").close()
    if not os.path.getsize(path):
        print("NOTE: src/nuvio_public_key.txt is empty. The app will work, but not signing in to Nuvio.")


def app():
    key()
    docker(".", FFMPEG, "bash /work/pkg/build_ppsa.sh", "pkg/build_ppsa.log")


def test():
    key()
    os.makedirs(os.path.join(ROOT, "previews"), exist_ok=True)
    docker(".", BUILDER, "cd /work/host-check && cargo run --release")


STEPS = {"images": [images], "helpers": [helpers], "app": [app], "test": [test], "all": [images, helpers, app, test]}
if len(sys.argv) != 2 or sys.argv[1] not in STEPS:
    sys.exit(__doc__)
for step in STEPS[sys.argv[1]]:
    step()
print("done")
