import hashlib, os, socketserver, subprocess, threading, zlib

PORT = 11119
SEG_SIZE = 768 * 1024  # 768 KiB per segment (standard Usenet article size)
TOTAL = 3 * SEG_SIZE + 12345  # 4 segments, final segment partial

# Deterministic binary payload including bytes that trigger yEnc escaping & dot-stuffing (0x00, 0x0A, 0x0D, 0x3D, '.')
raw = bytes(((i * 73 + (i >> 8) * 19) & 0xFF) for i in range(TOTAL))
raw_sha = hashlib.sha256(raw).hexdigest()

def yenc_encode(chunk, part_begin, part_end, total_size):
    out = bytearray()
    out += f"=ybegin part=1 total={total_size} line=128 size={total_size} name=sample.2026.2160p.mkv\r\n".encode()
    out += f"=ypart begin={part_begin} end={part_end}\r\n".encode()
    line_len = 0
    for b in chunk:
        e = (b + 42) & 0xFF
        if e in (0x00, 0x0A, 0x0D, 0x3D) or (line_len == 0 and e == ord('.')):
            out += b'=' + bytes([(e + 64) & 0xFF])
            line_len += 2
        else:
            out += bytes([e])
            line_len += 1
        if line_len >= 128:
            out += b'\r\n'
            line_len = 0
    if line_len > 0:
        out += b'\r\n'
    crc = zlib.crc32(chunk) & 0xFFFFFFFF
    out += f"=yend size={len(chunk)} part=1 pcrc32={crc:08x}\r\n".encode()
    # NNTP dot-stuffing
    stuffed = out.replace(b"\r\n.", b"\r\n..")
    return stuffed + b".\r\n"

articles = {}
seg_xml = []
idx = 0
pos = 0
while pos < TOTAL:
    idx += 1
    end = min(pos + SEG_SIZE, TOTAL)
    chunk = raw[pos:end]
    msgid = f"seg{idx}.sample@test.local"
    body = yenc_encode(chunk, pos + 1, end, TOTAL)
    articles[msgid] = body
    seg_xml.append(f'      <segment bytes="{len(body)}" number="{idx}">{msgid}</segment>')
    pos = end

# Deliberately reverse segments inside the NZB to verify sorting!
seg_xml.reverse()
nzb = f"""<?xml version="1.0" encoding="UTF-8"?>
<nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
  <file poster="test" date="1700000000" subject='[01/02] "sample.nfo" yEnc (1/1)'>
    <segments><segment bytes="100" number="1">nfo@test.local</segment></segments>
  </file>
  <file poster="test" date="1700000000" subject='[02/02] "sample.2026.2160p.mkv" yEnc (1/{idx})'>
    <segments>
{chr(10).join(seg_xml)}
    </segments>
  </file>
</nzb>
"""
open("/tmp/test.nzb", "w").write(nzb)

class MockNNTP(socketserver.StreamRequestHandler):
    def handle(self):
        self.wfile.write(b"200 MockNNTP ready\r\n")
        self.wfile.flush()
        user = None
        while True:
            line = self.rfile.readline()
            if not line:
                break
            cmd = line.decode("utf-8", errors="replace").strip()
            if cmd.upper().startswith("AUTHINFO USER "):
                user = cmd.split(None, 2)[2]
                self.wfile.write(b"381 Password required\r\n")
            elif cmd.upper().startswith("AUTHINFO PASS "):
                pw = cmd.split(None, 2)[2]
                if user == "testuser" and pw == "testpass":
                    self.wfile.write(b"281 Auth ok\r\n")
                else:
                    self.wfile.write(b"481 Auth failed\r\n")
            elif cmd.upper().startswith("BODY <") and cmd.endswith(">"):
                msgid = cmd[6:-1]
                if msgid in articles:
                    self.wfile.write(f"222 0 <{msgid}> body follows\r\n".encode())
                    self.wfile.write(articles[msgid])
                else:
                    self.wfile.write(b"430 No such article\r\n")
            elif cmd.upper() == "QUIT":
                self.wfile.write(b"205 Bye\r\n")
                self.wfile.flush()
                break
            else:
                self.wfile.write(b"500 Unknown\r\n")
            self.wfile.flush()

srv = socketserver.TCPServer(("127.0.0.1", PORT), MockNNTP)
srv.allow_reuse_address = True
threading.Thread(target=srv.serve_forever, daemon=True).start()

res = subprocess.run(["/tmp/test_phase2a", "/tmp/test.nzb", str(PORT), "/tmp/out.mkv"], capture_output=True, text=True)
print(res.stdout, end="")
if res.stderr:
    print("STDERR:", res.stderr)
srv.shutdown()
assert res.returncode == 0, f"C test failed rc={res.returncode}"
out_sha = hashlib.sha256(open("/tmp/out.mkv", "rb").read()).hexdigest()
print(f"EXPECTED SHA: {raw_sha}")
print(f"ACTUAL   SHA: {out_sha}")
assert out_sha == raw_sha, "SHA mismatch!"
print("ALL PHASE 2A UNIT TESTS PASSED (100% BYTE-EXACT + CRC32 + SORTING + VIDEO PICK)")
