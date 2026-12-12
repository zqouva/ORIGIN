# @author: zqouva/makellik/sacredludt/anthropophagomania
# @description: human-process speedpaint (3/4 tilt, guidelines, mistakes, side-quests, gradual sketch fade)
# @purpose: replicate real human drawing flow instead of robotic ai fades
# @timestamp: 2026-12-08

import math, pathlib
import numpy as np
import imageio.v2 as imageio
from PIL import Image, ImageDraw

W, H = 480, 640

def bez(d, p0, p1, p2, p3, rgba, w=2.5, steps=32):
    pts = []
    for i in range(steps + 1):
        t = i / steps
        u = 1.0 - t
        x = u**3*p0[0] + 3*u**2*t*p1[0] + 3*u*t**2*p2[0] + t**3*p3[0]
        y = u**3*p0[1] + 3*u**2*t*p1[1] + 3*u*t**2*p2[1] + t**3*p3[1]
        pts.append((x, y))
    for i in range(len(pts)-1):
        t = i / steps
        p = max(0.2, math.sin(math.pi * t) ** 0.5)
        d.line([pts[i], pts[i+1]], fill=rgba, width=max(1, int(round(w*p))))

def run():
    out_dir = pathlib.Path("renders/benchmarks/2026-12-08")
    out_dir.mkdir(parents=True, exist_ok=True)
    frames = []

    bg = Image.new("RGBA", (W, H), (246, 245, 248, 255))
    sketch = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    lineart = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    flats = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    shade = Image.new("RGBA", (W, H), (0, 0, 0, 0))

    def snap(sketch_alpha=1.0, n=3):
        comp = bg.copy()
        comp = Image.alpha_composite(comp, flats)
        comp = Image.alpha_composite(comp, shade)
        if sketch_alpha > 0.01:
            s = sketch.copy()
            r, g, b, a = s.split()
            a = a.point(lambda v: int(v * sketch_alpha))
            s = Image.merge("RGBA", (r, g, b, a))
            comp = Image.alpha_composite(comp, s)
        comp = Image.alpha_composite(comp, lineart)
        arr = np.array(comp.convert("RGB"))
        for _ in range(n):
            frames.append(arr)

    ds = ImageDraw.Draw(sketch, "RGBA")
    # 1. Real guidelines (3/4 head tilt, not straight-on)
    ds.ellipse([135, 115, 235, 215], outline=(90, 145, 235, 150), width=2)
    bez(ds, (195, 115), (205, 165), (200, 200), (188, 232), (90, 145, 235, 150), 2)
    bez(ds, (138, 168), (175, 178), (210, 176), (234, 162), (90, 145, 235, 150), 2)
    snap(1.0, 4)

    # 2. Mistake + undo on shoulder pose
    ds.line([(165, 235), (105, 310)], fill=(235, 95, 115, 160), width=2)
    snap(1.0, 2)
    ds.line([(165, 235), (105, 310)], fill=(0, 0, 0, 0), width=5)
    bez(ds, (165, 235), (140, 275), (125, 315), (118, 355), (90, 145, 235, 150), 2)
    snap(1.0, 3)

    # 3. Side quest: doodle the puppy cream pastry on the right
    dl = ImageDraw.Draw(lineart, "RGBA")
    dl.ellipse([330, 350, 380, 392], outline=(55, 45, 50, 255), width=2)
    dl.ellipse([342, 366, 348, 372], fill=(55, 45, 50, 255))
    dl.ellipse([362, 366, 368, 372], fill=(55, 45, 50, 255))
    snap(0.75, 4)

    # 4. Lineart over gradually fading sketch (eyes -> hair -> bonnet -> capelet)
    bez(dl, (152, 166), (162, 160), (172, 162), (178, 168), (42, 36, 44, 255), 3)
    bez(dl, (198, 166), (206, 160), (216, 162), (222, 168), (42, 36, 44, 255), 3)
    snap(0.45, 4)
    bez(dl, (140, 155), (132, 195), (138, 222), (155, 232), (42, 36, 44, 255), 2.5)
    bez(dl, (226, 155), (232, 195), (222, 222), (188, 232), (42, 36, 44, 255), 2.5)
    snap(0.25, 4)

    # 5. Base flats (cleanly separated from background)
    df = ImageDraw.Draw(flats, "RGBA")
    df.ellipse([140, 125, 230, 232], fill=(252, 226, 218, 255))
    df.polygon([(135, 240), (225, 240), (255, 355), (105, 355)], fill=(212, 54, 72, 255))
    snap(0.0, 4)

    # 6. Cel shadow + blush
    dsh = ImageDraw.Draw(shade, "RGBA")
    dsh.ellipse([150, 178, 168, 188], fill=(245, 145, 162, 130))
    dsh.ellipse([204, 176, 220, 186], fill=(245, 145, 162, 130))
    snap(0.0, 6)

    mp4 = out_dir / "human_speedpaint(2026-12-08).mp4"
    png = out_dir / "human_final(2026-12-08).png"
    imageio.mimsave(mp4, frames, fps=12, codec="libx264")
    final = Image.alpha_composite(Image.alpha_composite(bg, flats), Image.alpha_composite(shade, lineart))
    final.save(png)
    print("wrote", mp4, png)

if __name__ == "__main__":
    run()
PYEOF