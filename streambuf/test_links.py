"""Links with a login, a port, spaces and redirects (runs in Docker, see test_update.sh)."""
import base64, http.server, os, random, socketserver, subprocess, threading, time, urllib.error, urllib.parse, urllib.request

FILM = random.Random(5).randbytes(3_000_000)
LOGIN = "Basic " + base64.b64encode(b"me@home:p:w%d").decode()
SEEN = []


class Web(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def answer(self, code, **h):
        self.send_response(code)
        for k, v in h.items():
            self.send_header(k.replace("_", "-"), v)
        self.end_headers()

    def do_GET(self, body=True):
        port = self.server.server_port
        auth = self.headers.get("Authorization")
        SEEN.append((port, self.path, self.headers.get("Host"), auth))
        p = self.path
        if p.startswith("/go/"):
            to = urllib.parse.parse_qs(p.split("?", 1)[1])["to"][0]
            return self.answer(302, Location=to, Content_Length="0")
        if p.startswith("/locked/") and auth != LOGIN:
            return self.answer(401, Content_Length="0")
        if p.split("?")[0] not in ("/locked/film.mkv", "/open/film.mkv", "/open/a%20film.mkv"):
            return self.answer(404, Content_Length="0")
        a, b = 0, len(FILM) - 1
        r = self.headers.get("Range")
        if r:
            x, y = r.split("=")[1].split("-"); a = int(x); b = min(int(y or b), b)
        h = {"Accept_Ranges": "bytes", "Content_Length": str(b - a + 1)}
        if r:
            h["Content_Range"] = "bytes %d-%d/%d" % (a, b, len(FILM))
        self.answer(206 if r else 200, **h)
        if body:
            self.wfile.write(FILM[a:b + 1])

    def do_HEAD(self):
        self.do_GET(False)


class Srv(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True

    def handle_error(self, *a):
        pass


for port in (9601, 9602):
    threading.Thread(target=Srv(("127.0.0.1", port), Web).serve_forever, daemon=True).start()
helper = subprocess.Popen(["/tmp/sb"], stderr=open("/tmp/asan2.txt", "w"))
for _ in range(100):
    try:
        urllib.request.urlopen("http://127.0.0.1:8787/update", timeout=5); break
    except OSError:
        time.sleep(0.1)

failed = 0


def check(what, url, plays=True):
    global failed
    SEEN.clear()
    try:
        got = urllib.request.urlopen("http://127.0.0.1:8787/proxy?url=" + urllib.parse.quote(url, safe=""), timeout=30).read()
    except (urllib.error.HTTPError, OSError) as e:
        got = str(e)
    ok = (got == FILM) == plays
    ok = ok and all(host == "127.0.0.1:%d" % port for port, _, host, _ in SEEN)
    ok = ok and not any(auth for port, _, _, auth in SEEN if port == 9602)
    failed += not ok
    print("PASS" if ok else "FAIL", what, "" if ok else (got[:80], SEEN[:4]), flush=True)


ME = "http://me%40home:p%3Aw%25d@127.0.0.1:9601"
NO = "http://127.0.0.1:9601"
go = lambda base, to: base + "/go/here/x?to=" + urllib.parse.quote(to, safe="")
check("plain link", NO + "/open/film.mkv")
check("login in the link", ME + "/locked/film.mkv")
check("no login", NO + "/locked/film.mkv", False)
check("wrong login", "http://me:no@127.0.0.1:9601/locked/film.mkv", False)
check("spaces", NO + "/open/a film.mkv")
check("redirect from the top", go(ME, "/locked/film.mkv"))
check("redirect next to it", go(NO, "../../open/film.mkv"))
check("redirect with dots", go(NO, "./.././../open/./film.mkv?a=/../b"))
check("redirect without scheme", go(NO, "//127.0.0.1:9601/open/film.mkv"))
check("redirect with an address inside", go(NO, "/open/film.mkv?from=http://x.example/"))
check("redirect to another server, login stays behind", go(ME, "http://127.0.0.1:9602/open/film.mkv"))
check("another server that wants a login", go(ME, "http://127.0.0.1:9602/locked/film.mkv"), False)
check("redirect to mailto", go(NO, "mailto:me"), False)
check("very long login", "http://%s:x@127.0.0.1:9601/open/film.mkv" % ("a" * 900), False)
check("no server", "http://me:x@/open/film.mkv", False)
check("still alive", NO + "/open/film.mkv")
helper.terminate()
err = open("/tmp/asan2.txt").read()
if "ERROR: AddressSanitizer" in err or "runtime error" in err:
    failed += 1; print(err[:3000])
print("LINKS: %d FAILED" % failed if failed else "ALL LINK TESTS PASSED")
raise SystemExit(bool(failed))
