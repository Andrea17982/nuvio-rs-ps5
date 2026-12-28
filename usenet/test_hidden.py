"""Plays scrambled posts from a make-believe Usenet server (runs in Docker, see test_hidden.sh)."""
import hashlib
import json
import os
import random
import socketserver
import struct
import subprocess
import threading
import time
import urllib.error
import urllib.request
import zlib

random.seed(5)
ART = {}


def vint(n):
    out = b""
    while True:
        out += bytes([(n & 127) | (128 if n > 127 else 0)])
        n >>= 7
        if not n:
            return out


def head(body):
    h = vint(len(body)) + body
    return struct.pack("<I", zlib.crc32(h)) + h


def rar5(data, size, enc=False):
    parts = [data[i:i + size] for i in range(0, len(data), size)]
    out = []
    for i, p in enumerate(parts):
        flags = 2 | (8 if i else 0) | (16 if i + 1 < len(parts) else 0)
        name = b"film.mkv"
        extra = b""
        if enc:
            extra = vint(3) + vint(1) + b"\0\0"
            flags |= 1
        body = vint(2) + vint(flags) + (vint(len(extra)) if enc else b"") + vint(len(p)) + vint(0) + vint(len(data)) + vint(32) + vint(0) + vint(0) + vint(len(name)) + name + extra
        main = vint(1) + vint(0) + (vint(1) if not i else vint(3) + vint(i))
        out.append(b"Rar!\x1a\x07\x01\0" + head(main) + head(body) + p + head(vint(5) + vint(0) + vint(0)))
    return out


def rar4(data, size):
    parts = [data[i:i + size] for i in range(0, len(data), size)]
    out = []
    for i, p in enumerate(parts):
        name = b"film.mkv"
        fl = 0x8000 | (1 if i else 0) | (2 if i + 1 < len(parts) else 0)
        h = struct.pack("<BHHIIBIIBBHI", 0x74, fl, 32 + len(name), len(p), len(data), 0, 0, 0, 20, 0x30, len(name), 0) + name
        out.append(b"Rar!\x1a\x07\0" + b"\0\0" + struct.pack("<BHH", 0x73, 1, 13) + b"\0" * 6 + b"\0\0" + h + p)
    return out


def post(files, seg=20000):
    x = "<nzb>"
    for name, data in files:
        x += '<file subject="&quot;%s&quot; yEnc (1/9)"><segments>' % name
        n = -(-len(data) // seg)
        for i in range(n):
            d = data[i * seg:(i + 1) * seg]
            mid = "%032x@t" % random.getrandbits(128)
            e = b""
            for k in range(0, len(d), 128):
                for c in d[k:k + 128]:
                    c = (c + 42) & 255
                    e += bytes([61, (c + 64) & 255]) if c in (0, 10, 13, 61, 46) else bytes([c])
                e += b"\r\n"
            ART[mid] = b"=ybegin part=%d total=%d line=128 size=%d name=x\r\n=ypart begin=%d end=%d\r\n" % (i + 1, n, len(data), i * seg + 1, i * seg + len(d)) + e + b"=yend size=%d part=%d pcrc32=%08x\r\n" % (len(d), i + 1, zlib.crc32(d))
            x += '<segment bytes="%d" number="%d">%s</segment>' % (len(d), i + 1, mid)
        x += "</segments></file>"
    return (x + "</nzb>").encode()


class News(socketserver.StreamRequestHandler):
    def handle(self):
        self.wfile.write(b"200 hi\r\n")
        for line in self.rfile:
            w = line.decode("latin1").strip()
            if w.upper().startswith("AUTHINFO USER"):
                self.wfile.write(b"381 more\r\n")
            elif w.upper().startswith("AUTHINFO"):
                self.wfile.write(b"281 ok\r\n")
            elif w.upper().startswith(("BODY", "ARTICLE")):
                b = ART.get(w.split("<")[-1].rstrip(">"))
                self.wfile.write(b"430 no\r\n" if b is None else b"222 body\r\n" + b + b".\r\n")
            elif w.upper() == "QUIT":
                return
            else:
                self.wfile.write(b"200 ok\r\n")


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


threading.Thread(target=Server(("127.0.0.1", 1119), News).serve_forever, daemon=True).start()
os.makedirs("/data/usenet", exist_ok=True)
json.dump({"host": "127.0.0.1", "port": 1119, "tls": False, "user": "a", "pass": "b", "conns": 6}, open("/data/usenet/config.json", "w"))
helper = subprocess.Popen(["/tmp/un"], stdout=open("/tmp/un.out", "w"), stderr=subprocess.STDOUT)
time.sleep(2)
B = "http://127.0.0.1:8788"


def play(files, want, rng=None):
    try:
        j = json.load(urllib.request.urlopen(urllib.request.Request(B + "/nzb", post(files), method="POST"), timeout=20))
        r = urllib.request.Request(j["stream_url"], headers={"Range": "bytes=%d-%d" % rng} if rng else {})
        got = urllib.request.urlopen(r, timeout=60).read()
        want = want[rng[0]:rng[1] + 1] if rng and want else want
        return "PLAYS" if got == want else "WRONG BYTES %d of %d" % (len(got), len(want or b""))
    except urllib.error.HTTPError as e:
        return e.read().decode()
    except OSError as e:
        return "NO ANSWER %s" % e


film = b"\x1a\x45\xdf\xa3" + random.randbytes(1500000)
rnd = lambda: "%032x" % random.getrandbits(128)
bad = 0


def check(what, result, want):
    global bad
    ok = want in result
    bad += not ok
    print("PASS" if ok else "FAIL", what, "->", result[:90], flush=True)


r5 = [(rnd(), p) for p in rar5(film, 100000)]
par = [(rnd(), b"PAR2\0PKT" + random.randbytes(90000)) for _ in range(3)]
mix = r5 + par
random.shuffle(mix)
check("scrambled names and order, RAR5 + repair files", play(mix, film), "PLAYS")
check("the same, jumping into the middle", play(mix, film, (733333, 901234)), "PLAYS")
check("a part is missing", play([f for f in mix if f is not r5[4]], film), "missing")
check("scrambled RAR4 in posted order", play([(rnd(), p) for p in rar4(film, 100000)], film), "PLAYS")
check("unknown pieces (the Limitless case)", play([(rnd(), random.randbytes(100000)) for _ in range(12)], film), "packed")
check("scrambled, locked with a password", play([(rnd(), p) for p in rar5(film, 100000, True)], film), "packed")
check("normal names", play([("film.part%02d.rar" % (i + 1), p) for i, p in enumerate(rar5(film, 100000))], film), "PLAYS")
check("one plain file with extras", play([("film.mkv", film), ("a.nfo", b"x" * 500), ("b.par2", b"y" * 5000)], film), "PLAYS")
check("one plain file, scrambled name", play([(rnd(), film)] + par, film), "PLAYS")
# Sizes near 2^64: the first sends an unchecked parser back to the start, for ever.
# Neither is an archive then, so the file is served as it is.
loop = b"Rar!\x1a\x07\x01\0" + head(vint(3) + vint(2) + vint(2**64 - 17)) + b"\0" * 100
name = b"Rar!\x1a\x07\x01\0" + head(vint(2) + vint(2) + vint(9) + vint(0) * 5 + vint(2**64 - 1)) + b"\0" * 100
check("RAR5 with an absurd data size", play([("film.part01.rar", loop)], loop), "PLAYS")
check("RAR5 with an absurd name length", play([("film.part01.rar", name)], name), "PLAYS")
helper.terminate()
out = open("/tmp/un.out").read()
print("memory checker:", "clean" if "ERROR" not in out and "runtime error" not in out else out[-1500:])
print("ALL GOOD" if not bad else "%d FAILED" % bad)
print("\n".join(l for l in open("/data/usenet/usenet.log").read().splitlines() if "set" in l)[-1500:])
