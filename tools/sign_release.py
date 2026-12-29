#!/usr/bin/env python3
"""Signs a release zip, so that the app accepts it as an update: writes <zip>.sig.

    python tools/sign_release.py 0.14.8 dist/Nuvio-RS-PS5-v0.14.8.zip path/to/private-key.pem

Runs openssl in the builder image. The private key stays where it is.
"""
# SPDX-License-Identifier: GPL-3.0-or-later
import hashlib
import json
import os
import subprocess
import sys
import zipfile

version, path, key = sys.argv[1:]
data = open(path, "rb").read()
a, b, c = map(int, version.split("."))
inside = json.loads(zipfile.ZipFile(path).read("PPSA98787/sce_sys/param.json"))["contentVersion"]
if inside != "%02d.%03d.%03d" % (a + 1, b, c):
    sys.exit("the zip says %s, not %s" % (inside, version))
text = "nuvio-rs-update 1\nversion %s\nsize %d\nsha256 %s\n" % (version, len(data), hashlib.sha256(data).hexdigest())
folder, name = os.path.split(os.path.abspath(key))
run = ["docker", "run", "--rm", "-i", "-v", folder + ":/k:ro", "nuvio-rs-builder:latest", "openssl", "dgst", "-sha256", "-sign", "/k/" + name]
sig = subprocess.run(run, input=text.encode(), stdout=subprocess.PIPE, check=True).stdout
with open(path + ".sig", "wb") as f:
    f.write((text + "sig %s\n" % sig.hex()).encode())
print("signed", os.path.basename(path), len(sig), "bytes")