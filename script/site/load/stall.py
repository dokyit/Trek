"""stall.py PORT ROOT [REGEX]  -- a static server for checking that a page can't be held up.
A request whose path matches REGEX is accepted and never answered, as a stalled connection would be.
Everything else is served from ROOT. Local use only (127.0.0.1)."""
import sys, re, time, functools, select, socket
from http.server import ThreadingHTTPServer, SimpleHTTPRequestHandler
port, root = int(sys.argv[1]), sys.argv[2]
stall = re.compile(sys.argv[3]) if len(sys.argv) > 3 and sys.argv[3] else None
class H(SimpleHTTPRequestHandler):
    def do_GET(self):
        if stall and stall.search(self.path):
            sys.stderr.write(f"stalled {self.path}\n"); sys.stderr.flush()
            t = time.time()
            while time.time() - t < 3600:   # wait without answering; say when the browser gives the request up
                if select.select([self.connection], [], [], 1)[0]:
                    try: gone = not self.connection.recv(1, socket.MSG_PEEK)
                    except OSError: gone = True
                    if gone:
                        sys.stderr.write(f"given up by the browser after {time.time() - t:.1f} s: {self.path}\n"); sys.stderr.flush(); break
            self.close_connection = True; return
        try: super().do_GET()
        except (BrokenPipeError, ConnectionResetError): pass   # the browser closed the page mid-file
    def log_message(self, *a): pass
ThreadingHTTPServer.daemon_threads = True
ThreadingHTTPServer(("127.0.0.1", port), functools.partial(H, directory=root)).serve_forever()
