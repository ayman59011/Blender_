#!/usr/bin/env python3
"""
Blender Desktop Bridge (Optional LAN Wi-Fi Companion for blender-mobile-rs v1.6.0).
Run on your PC:
    python3 tools/blender_desktop_bridge.py --port 8765
Or inside Blender Scripting workspace. Receives .glb / .brs files pushed from the phone
and saves them into ./bridge_inbox/ for Cycles rendering or live editing.
"""
import argparse
import os
from http.server import BaseHTTPRequestHandler, HTTPServer

INBOX = os.path.abspath("bridge_inbox")


class BridgeHandler(BaseHTTPRequestHandler):
    def do_POST(self):
        if self.path != "/sync":
            self.send_error(404)
            return
        os.makedirs(INBOX, exist_ok=True)
        length = int(self.headers.get("Content-Length", "0"))
        name = os.path.basename(self.headers.get("X-Filename", "scene.glb"))
        data = self.rfile.read(length)
        out = os.path.join(INBOX, name)
        with open(out, "wb") as f:
            f.write(data)
        self.send_response(200)
        self.send_header("Content-Type", "text/plain")
        self.end_headers()
        self.wfile.write(f"Saved {len(data)} bytes to {out}\n".encode("utf-8"))

    def log_message(self, fmt, *args):
        print("[Bridge]", fmt % args)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--host", default="0.0.0.0")
    p.add_argument("--port", type=int, default=8765)
    args = p.parse_args()
    print(f"Blender Desktop Bridge listening on http://{args.host}:{args.port}/sync -> {INBOX}")
    HTTPServer((args.host, args.port), BridgeHandler).serve_forever()


if __name__ == "__main__":
    main()
