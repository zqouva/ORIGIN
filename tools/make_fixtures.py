#!/usr/bin/env python3
"""Generate the pipeline's fixture set.

These are synthetic images — gradients, bands, a lit disc on a field — produced
by this script so the whole pipeline can be exercised end to end on a machine
with no network and no dataset. They are not art and must never be used to
train anything real; each one ships with a `.txt` sidecar so the tag path and
the caption path are both covered.
"""

from __future__ import annotations

import math
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "pipeline" / "fixtures"

CAPTIONS = [
    "1girl, solo, portrait, blue hair, smile, soft light",
    "1girl, solo, upper body, red ribbon, serious, rim light",
    "scenery, city, night, rain, streetlight, wet road",
    "scenery, forest, morning, mist, sunbeam, depth of field",
    "still life, cup, table, window light, shallow focus",
    "abstract, gradient, warm, orange, smooth",
    "abstract, gradient, cool, teal, smooth",
    "abstract, bands, pastel, soft",
    "1boy, solo, profile, coat, snow, cold light",
    "scenery, desert, dusk, long shadow, minimal",
    "still life, bottle, glass, highlight, dark background",
    "abstract, cells, green, organic",
    "scenery, ocean, horizon, cloud, calm",
    "portrait, silhouette, backlight, warm",
]


def make(i: int, size: int = 768) -> "object":
    import numpy as np
    from PIL import Image, ImageDraw

    shapes = [(768, 768), (832, 608), (896, 512), (1024, 576), (640, 896)]
    w, h = shapes[i % len(shapes)]
    if size != 768:
        k = size / 768
        w, h = int(w * k), int(h * k)
    ys, xs = np.mgrid[0:h, 0:w]
    u = xs / max(1, w - 1)
    v = ys / max(1, h - 1)

    rng = np.random.default_rng(i * 7919 + 13)
    hue = (i * 0.137) % 1.0
    a = np.stack(
        [
            0.5 + 0.5 * np.sin(2 * math.pi * (hue + u * 0.6 + v * 0.2)),
            0.5 + 0.5 * np.sin(2 * math.pi * (hue + 0.33 + u * 0.3 - v * 0.4)),
            0.5 + 0.5 * np.sin(2 * math.pi * (hue + 0.66 + u * 0.1 + v * 0.5)),
        ],
        axis=-1,
    )
    if i % 4 == 0:
        a = np.repeat(a.mean(axis=2, keepdims=True), 3, axis=2)
    bands = (np.floor((v + 0.15 * np.sin(u * 6.0)) * (4 + i % 5)) % 2)[..., None]
    a = a * (0.72 + 0.28 * bands)
    vign = 1.0 - 0.45 * ((u - 0.5) ** 2 + (v - 0.5) ** 2)
    a = np.clip(a * vign[..., None], 0, 1)
    a += rng.normal(0, 0.012, a.shape)
    img = Image.fromarray((np.clip(a, 0, 1) * 255).astype("uint8"), "RGB")

    d = ImageDraw.Draw(img, "RGBA")
    cx, cy = w * (0.35 + 0.3 * ((i * 37) % 100) / 100), h * 0.5
    r = h * (0.16 + 0.06 * (i % 4))
    d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=(255, 250, 240, 210))
    d.ellipse(
        [cx - r * 0.55, cy - r * 0.55, cx + r * 0.55, cy + r * 0.55],
        fill=(40 + 10 * i, 60, 90, 200),
    )
    for k in range(3 + i % 4):
        y = h * (0.12 + 0.1 * k)
        d.rectangle([0, y, w, y + 3 + k], fill=(250, 250, 250, 60))
    return img


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    for i in range(len(CAPTIONS)):
        img = make(i)
        stem = OUT / f"fixture-{i:02d}"
        img.save(stem.with_suffix(".png"), optimize=True)
        stem.with_suffix(".txt").write_text(CAPTIONS[i] + "\n")
    print(f"{len(CAPTIONS)} fixtures written to {OUT}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
