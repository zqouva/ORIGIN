#!/usr/bin/env python3
"""Render the same prompts through both composition paths and save the frames.

Usage:  python3 rendering/render_ab.py [width] [height] [samples]
Writes PNGs into renders/ and prints wall time per frame.
"""
import base64
import json
import os
import sys
import time
import urllib.request

BASE = os.environ.get("ORIGIN_BASE", "http://127.0.0.1:3000")
OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "..", "renders")

PROMPTS = [
    ("mug", "a ceramic mug on a wooden table, warm light, close up"),
    ("portrait", "portrait of a person, soft light, shallow framing"),
    ("street", "street with buildings, cool light, wide shot"),
    ("room", "a desk in a room, lamp, warm light"),
    ("tree", "a tree on stone, daylight"),
]


def post(path, body, timeout=180):
    data = json.dumps(body).encode()
    req = urllib.request.Request(
        BASE + path, data=data, headers={"Content-Type": "application/json"}
    )
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read().decode())


def main():
    w = int(sys.argv[1]) if len(sys.argv) > 1 else 640
    h = int(sys.argv[2]) if len(sys.argv) > 2 else 480
    samples = int(sys.argv[3]) if len(sys.argv) > 3 else 2
    out = os.path.abspath(OUT)
    os.makedirs(out, exist_ok=True)
    only = os.environ.get("ONLY")

    for slug, prompt in PROMPTS:
        if only and slug != only:
            continue
        for renderer in ("gen0", "gen1"):
            t0 = time.time()
            res = post(
                "/api/generate",
                {
                    "description": prompt,
                    "width": w,
                    "height": h,
                    "seed": 424242,
                    "look": {"renderer": renderer, "samples": samples},
                },
            )
            dt = time.time() - t0
            png = base64.b64decode(res["png"])
            path = os.path.join(out, f"{slug}-{renderer}.png")
            with open(path, "wb") as f:
                f.write(png)
            rubric = res.get("rubric", {})
            print(
                f"{slug:9s} {renderer} {dt*1000:7.0f} ms  {len(png):7d} B  "
                f"passes={res.get('passes')}  total={rubric.get('total', 0):.3f}  "
                f"contrast={rubric.get('contrast', 0):.3f} edge={rubric.get('edge', 0):.3f}"
            )


if __name__ == "__main__":
    main()
