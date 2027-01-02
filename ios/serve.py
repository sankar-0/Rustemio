# A folder over http, parts of files too, which python's own server does not do: python3 serve.py folder port
import http.server, os, re, sys
class H(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        p, m = self.translate_path(self.path), re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
        if not m or not os.path.isfile(p): return super().do_GET()
        n = os.path.getsize(p); a = int(m[1]); b = min(int(m[2] or n - 1), n - 1)
        if a > b: return self.send_error(416)
        self.send_response(206)
        for k, v in [("Content-Type", self.guess_type(p)), ("Accept-Ranges", "bytes"), ("Content-Range", f"bytes {a}-{b}/{n}"), ("Content-Length", str(b - a + 1))]: self.send_header(k, v)
        self.end_headers()
        with open(p, "rb") as f: f.seek(a); self.wfile.write(f.read(b - a + 1))
os.chdir(sys.argv[1]); http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[2])), H).serve_forever()
