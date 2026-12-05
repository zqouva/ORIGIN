#!/usr/bin/env python3
"""ORIGIN frame statistics — the measurement behind docs/gen2/J-benchmark.md §1.

Reports, for every PNG given, the numbers that separate a constructed frame from
an illustration:

    flat_area    fraction of pixels whose luminance gradient is < 0.5 dE/px
                 (a large value means big areas of exactly one colour)
    edge_area    fraction above 4 dE/px (hair, lashes, folds, seams)
    colours_q    distinct colours after quantising to 32 levels per channel
    meanC, p95C  CIELAB chroma mean and 95th percentile (saturation, honestly)
    sigmaL       standard deviation of CIELAB L (is the value range used?)

No dependencies beyond numpy. PNG decoding is done by hand (zlib + the five
filter types) because Pillow is not installed in this workspace and adding it
just to read four files would be silly.

    ./.venv/bin/python tools/imgstat.py bench/gen2/*.png
"""
from __future__ import annotations

import struct
import sys
import zlib

import numpy as np

FLAT_GRAD = 0.5   # dE per pixel
EDGE_GRAD = 4.0   # dE per pixel


def read_png(path: str) -> np.ndarray:
    """Decode an 8-bit RGB/RGBA/grey PNG into float RGB in [0,1]."""
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    pos, w, h, colour_type, idat = 8, 0, 0, 2, bytearray()
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos:pos + 4])
        kind = data[pos + 4:pos + 8]
        chunk = data[pos + 8:pos + 8 + length]
        if kind == b"IHDR":
            w, h, depth, colour_type = struct.unpack(">IIBB", chunk[:10])
            if depth != 8:
                raise ValueError(f"{path}: only 8-bit PNGs are supported")
        elif kind == b"IDAT":
            idat += chunk
        elif kind == b"IEND":
            break
        pos += 12 + length
    raw = zlib.decompress(bytes(idat))
    channels = {0: 1, 2: 3, 4: 2, 6: 4}[colour_type]
    stride = w * channels
    out = np.zeros((h, stride), np.int32)
    prev = np.zeros(stride, np.int32)
    i = 0
    for y in range(h):
        filt = raw[i]
        i += 1
        line = np.frombuffer(raw[i:i + stride], np.uint8).astype(np.int32).copy()
        i += stride
        if filt == 0:
            cur = line
        elif filt == 1:                      # Sub
            cur = line.copy()
            for x in range(channels, stride):
                cur[x] = (cur[x] + cur[x - channels]) & 255
        elif filt == 2:                      # Up
            cur = (line + prev) & 255
        elif filt == 3:                      # Average
            cur = line.copy()
            for x in range(stride):
                a = cur[x - channels] if x >= channels else 0
                cur[x] = (cur[x] + ((a + prev[x]) >> 1)) & 255
        elif filt == 4:                      # Paeth
            cur = line.copy()
            for x in range(stride):
                a = cur[x - channels] if x >= channels else 0
                b = prev[x]
                c = prev[x - channels] if x >= channels else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                cur[x] = (cur[x] + (a if pa <= pb and pa <= pc else (b if pb <= pc else c))) & 255
        else:
            raise ValueError(f"{path}: unknown filter {filt}")
        out[y] = cur
        prev = cur
    img = out.reshape(h, w, channels)[:, :, :3]
    return img.astype(np.float64) / 255.0


def srgb_to_linear(c: np.ndarray) -> np.ndarray:
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def linear_to_lab(rgb: np.ndarray) -> np.ndarray:
    m = np.array([[0.4124, 0.3576, 0.1805],
                  [0.2126, 0.7152, 0.0722],
                  [0.0193, 0.1192, 0.9505]])
    xyz = rgb @ m.T / np.array([0.95047, 1.0, 1.08883])
    f = np.where(xyz > 0.008856, np.cbrt(xyz), 7.787 * xyz + 16.0 / 116.0)
    return np.stack([116 * f[..., 1] - 16,
                     500 * (f[..., 0] - f[..., 1]),
                     200 * (f[..., 1] - f[..., 2])], -1)


def stats(path: str) -> dict:
    rgb = read_png(path)
    lab = linear_to_lab(srgb_to_linear(rgb))
    lum = lab[..., 0]
    gy, gx = np.gradient(lum)
    grad = np.sqrt(gx ** 2 + gy ** 2)
    quantised = (rgb * 31).astype(np.int32)
    colours = len(np.unique(quantised.reshape(-1, 3), axis=0))
    chroma = np.sqrt(lab[..., 1] ** 2 + lab[..., 2] ** 2)
    return {
        "path": path,
        "w": rgb.shape[1],
        "h": rgb.shape[0],
        "flat_area": float(np.mean(grad < FLAT_GRAD)),
        "edge_area": float(np.mean(grad > EDGE_GRAD)),
        "colours_q": colours,
        "meanC": float(chroma.mean()),
        "p95C": float(np.percentile(chroma, 95)),
        "sigmaL": float(lum.std()),
    }


def main(argv: list[str]) -> int:
    if len(argv) < 2:
        print(__doc__)
        return 2
    header = f"{'frame':28s} {'size':>10s} {'flat':>6s} {'edge':>7s} {'cols':>6s} " \
             f"{'meanC':>6s} {'p95C':>6s} {'sigmaL':>7s}"
    print(header)
    print("-" * len(header))
    for path in argv[1:]:
        s = stats(path)
        name = path.split("/")[-1]
        print(f"{name:28s} {s['w']}x{s['h']:<5d} {s['flat_area']:6.3f} "
              f"{s['edge_area']:7.4f} {s['colours_q']:6d} {s['meanC']:6.1f} "
              f"{s['p95C']:6.1f} {s['sigmaL']:7.1f}")
    print("\ntargets for a competent illustration (docs/gen2/J-benchmark.md §1.5):")
    print("  flat_area  < 0.55 (props) / < 0.45 (portrait)")
    print("  edge_area  > 0.090 (portrait)")
    print("  p95C       > 40     (portrait)")
    print("  sigmaL     28 .. 45 (portrait)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
