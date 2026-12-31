#!/usr/bin/env python3
"""A stand-in for a hosted OpenAI-compatible provider, on this computer only.

    python3 script/perf/stand_in.py [--port 9911] [--connect-ms 70] [--trip-ms 20] [--think-ms 300]

What a hosted provider costs is added by hand, so runs compare: a new connection's first request
waits `--connect-ms` (the TCP and TLS handshakes a loopback address hasn't got), every request
waits `--trip-ms` (there and back), and an answer's first word comes `--think-ms` after that.

One line per request on stdout: when it came (`at`, unix ms: `first_word` and `perf firstword`
print Return by the same clock), whether its connection was new, its method and path, how long the
body was, and `same`: how many characters it begins with that the request before it began with too,
which is what a provider's prompt cache could reuse. No text of a request is ever printed.
"""
import argparse
import json
import socket
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

last = {"body": b""}


def shared(a, b):
    """How many bytes `a` and `b` begin with together."""
    return next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    disable_nagle_algorithm = True

    def setup(self):
        super().setup()
        self.used = False

    def handle(self):
        try:
            super().handle()
        except ConnectionResetError:
            pass  # A session ended with its connection open.

    def log_message(self, *_):
        pass

    def came(self, body=b""):
        new, self.used = not self.used, True
        at = time.time() * 1000
        same = shared(last["body"], body)
        if body:
            last["body"] = body
        print(f"request at={at:.1f} new={int(new)} {self.command} {self.path} bytes={len(body)} same={same}", flush=True)
        time.sleep(((args.connect_ms if new else 0) + args.trip_ms) / 1000)

    def plain(self, status, body=b"{}"):
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def do_HEAD(self):
        self.came()
        self.plain(404)

    def do_GET(self):
        self.came()
        found = self.path.endswith("/models")
        self.plain(200 if found else 404, json.dumps({"data": [{"id": "stand-in"}]}).encode() if found else b"{}")

    def do_POST(self):
        self.came(self.rfile.read(int(self.headers.get("Content-Length", 0))))
        time.sleep(args.think_ms / 1000)
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        for delta, finish in (({"role": "assistant", "content": "one"}, None), ({}, "stop")):
            self.chunk("data: " + json.dumps({"choices": [{"index": 0, "delta": delta, "finish_reason": finish}]}) + "\n\n")
        self.chunk("data: [DONE]\n\n")
        self.wfile.write(b"0\r\n\r\n")

    def chunk(self, text):
        raw = text.encode()
        self.wfile.write(f"{len(raw):x}\r\n".encode() + raw + b"\r\n")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--port", type=int, default=9911)
    p.add_argument("--connect-ms", type=float, default=70)
    p.add_argument("--trip-ms", type=float, default=20)
    p.add_argument("--think-ms", type=float, default=300)
    args = p.parse_args()
    ThreadingHTTPServer.address_family = socket.AF_INET
    ThreadingHTTPServer(("127.0.0.1", args.port), Handler).serve_forever()
