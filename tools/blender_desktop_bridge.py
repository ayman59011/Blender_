#!/usr/bin/env python3
"""
Blender Desktop Bridge v2.2.0 (Two-Way LAN Wi-Fi Companion for blender-mobile-rs).
Run on your PC:
    python3 tools/blender_desktop_bridge.py --port 8765

Endpoints:
  GET  /status  -> returns JSON bridge status & whether `blender` CLI is detected
  POST /sync    -> saves incoming .glb / .brs into ./bridge_inbox/
  POST /render  -> saves incoming .glb, runs headless Blender Cycles render (if available),
                   and returns the rendered image/png bytes directly to the phone!
"""
import argparse
import json
import os
import shutil
import subprocess
import tempfile
from http.server import BaseHTTPRequestHandler, HTTPServer

INBOX = os.path.abspath("bridge_inbox")
BLENDER_BIN = shutil.which("blender")


def render_glb_with_blender(glb_path, out_png, samples=16, res_x=640, res_y=480):
    script = f"""
import bpy
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=r"{glb_path}")
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.samples = {samples}
sc.render.resolution_x = {res_x}
sc.render.resolution_y = {res_y}
sc.render.image_settings.file_format = 'PNG'
sc.render.filepath = r"{out_png}"
if not any(o.type == 'LIGHT' for o in sc.objects):
    bpy.ops.object.light_add(type='SUN', location=(4, -4, 6))
if not sc.camera:
    bpy.ops.object.camera_add(location=(5, -5, 4), rotation=(1.05, 0, 0.78))
    sc.camera = bpy.context.object
bpy.ops.render.render(write_still=True)
"""
    with tempfile.NamedTemporaryFile("w", suffix=".py", delete=False) as tf:
        tf.write(script)
        py_path = tf.name
    try:
        subprocess.check_call([BLENDER_BIN, "--background", "--python", py_path])
    finally:
        os.remove(py_path)


class BridgeHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/status":
            body = json.dumps({
                "ok": True,
                "version": "2.2.0",
                "blender": BLENDER_BIN or "",
                "inbox": INBOX,
            }).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        else:
            self.send_error(404)

    def do_POST(self):
        os.makedirs(INBOX, exist_ok=True)
        length = int(self.headers.get("Content-Length", "0"))
        name = os.path.basename(self.headers.get("X-Filename", "scene.glb"))
        data = self.rfile.read(length)
        out = os.path.join(INBOX, name)
        with open(out, "wb") as f:
            f.write(data)

        if self.path == "/sync":
            body = f"Saved {len(data)} bytes to {out}\n".encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return

        if self.path == "/render":
            if not BLENDER_BIN:
                msg = b"Blender CLI not found on PATH; scene saved to inbox."
                self.send_response(503)
                self.send_header("Content-Type", "text/plain")
                self.send_header("Content-Length", str(len(msg)))
                self.end_headers()
                self.wfile.write(msg)
                return
            out_png = os.path.join(INBOX, "cycles_render.png")
            try:
                render_glb_with_blender(out, out_png)
                with open(out_png, "rb") as f:
                    png = f.read()
                self.send_response(200)
                self.send_header("Content-Type", "image/png")
                self.send_header("Content-Length", str(len(png)))
                self.end_headers()
                self.wfile.write(png)
            except Exception as e:
                msg = f"Render failed: {e}".encode("utf-8")
                self.send_response(500)
                self.send_header("Content-Type", "text/plain")
                self.send_header("Content-Length", str(len(msg)))
                self.end_headers()
                self.wfile.write(msg)
            return

        self.send_error(404)

    def log_message(self, fmt, *args):
        print("[Bridge]", fmt % args)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--host", default="0.0.0.0")
    p.add_argument("--port", type=int, default=8765)
    args = p.parse_args()
    print(f"Blender Desktop Bridge v2.2.0 listening on http://{args.host}:{args.port}")
    print(f"  Blender CLI: {BLENDER_BIN or 'not found (sync-only mode)'}")
    HTTPServer((args.host, args.port), BridgeHandler).serve_forever()


if __name__ == "__main__":
    main()
