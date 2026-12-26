#!/usr/bin/env python3
"""Make the release zip from pkg/PPSA98787.

    python tools/make_release.py 0.14.5
"""
# SPDX-License-Identifier: GPL-3.0-or-later
import hashlib
import os
import re
import sys
import zipfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
VERSION = sys.argv[1].lstrip("v")
OUT = os.path.join(ROOT, "dist", "Nuvio-RS-PS5-v%s.zip" % VERSION)
APP = os.path.join(ROOT, "pkg", "PPSA98787")
WANT = {"eboot.bin", "assets/cacert.pem", "assets/ps5-streambuf.elf", "assets/ps5-usenet.elf", "sce_module/libc.prx",
        "sce_sys/icon0.png", "sce_sys/param.json", "sce_sys/pic0.dds", "sce_sys/pic0.png", "sce_sys/pic1.dds",
        "sce_sys/pic1.png"}
have = {os.path.relpath(os.path.join(r, f), APP).replace("\\", "/") for r, _, fs in os.walk(APP) for f in fs}
if have != WANT:
    sys.exit("missing: %s, unexpected: %s" % (sorted(WANT - have), sorted(have - WANT)))
eboot = open(os.path.join(APP, "eboot.bin"), "rb").read()
if ("v" + VERSION).encode() not in eboot:
    sys.exit("eboot.bin is not version " + VERSION)

os.makedirs(os.path.dirname(OUT), exist_ok=True)
with zipfile.ZipFile(OUT, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for n in sorted(have):
        z.write(os.path.join(APP, n), "PPSA98787/" + n)
    for src, name in (("docs/SETUP.txt", "SETUP.txt"), ("docs/usenet-config-example.json", "usenet-config-example.json"),
                      ("LICENSE", "LICENSE.txt"), ("THIRD_PARTY.md", "THIRD_PARTY.md")):
        text = open(os.path.join(ROOT, src), encoding="utf-8").read().replace("{VERSION}", VERSION)
        z.writestr(name, text.replace("\r\n", "\n").replace("\n", "\r\n"))
with zipfile.ZipFile(OUT) as z:
    assert z.testzip() is None
digest = hashlib.sha256(open(OUT, "rb").read()).hexdigest()
with open(OUT + ".sha256", "w", newline="\n") as f:
    f.write("%s  %s\n" % (digest, os.path.basename(OUT)))
print(OUT, "%.1f MB" % (os.path.getsize(OUT) / 1e6))
print("zip  ", digest)
print("eboot", hashlib.sha256(eboot).hexdigest())
