# @author: zqouva/makellik/sacredludt/anthropophagomania
# @description: ibispaint-x style human speedpaint generator (focal jumping, undo/lasso, layers)
# @purpose: generate realistic stroke-by-stroke anime speedpaint mp4
# @timestamp: 2026-12-08

import math, pathlib, random
import numpy as np
import imageio.v2 as imageio
from PIL import Image, ImageDraw, ImageFilter

W, H = 480, 640

def generate_ibispaint_speedpaint(out_mp4: str, out_png: str):
    frames = []
    sketch = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    lineart = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    flats = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    shadow = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    rim = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    bg = Image.new("RGBA", (W, H), (10, 12, 18, 255))

    def snap(show_sketch=True, n=2):
        comp = bg.copy()
        comp = Image.alpha_composite(comp, flats)
        comp = Image.alpha_composite(comp, shadow)
        if show_sketch:
            s_dim = sketch.copy()
            comp = Image.alpha_composite(comp, s_dim)
        comp = Image.alpha_composite(comp, lineart)
        comp = Image.alpha_composite(comp, rim)
        arr = np.array(comp.convert("RGB"))
        for _ in range(n):
            frames.append(arr)

    ds = ImageDraw.Draw(sketch, "RGBA")
    # 1. Loose construction (focal jump: head circle -> eye line -> jaw)
    ds.ellipse([185, 200, 295, 310], outline=(110, 175, 255, 110), width=2)
    snap(True, 3)
    ds.line([(185, 260), (295, 260)], fill=(110, 175, 255, 110), width=2)
    ds.line([(240, 195), (240, 338)], fill=(110, 175, 255, 110), width=2)
    snap(True, 3)
    # Mistake + Undo/Lasso correction on jaw
    ds.line([(185, 260), (210, 355), (240, 365)], fill=(255, 120, 140, 140), width=2)
    snap(True, 2)
    ds.line([(185, 260), (210, 355), (240, 365)], fill=(0, 0, 0, 0), width=4)  # undo
    ds.polygon([(192, 260), (205, 315), (240, 338), (275, 315), (288, 260)], outline=(110, 175, 255, 120), width=2)
    snap(True, 3)

    # 2. Clean Lineart (eyes first -> hair -> veil -> crown)
    dl = ImageDraw.Draw(lineart, "RGBA")
    dl.arc([196, 256, 230, 272], 10, 170, fill=(35, 42, 75, 255), width=3)
    dl.ellipse([250, 244, 294, 286], outline=(150, 165, 200, 255), width=2)
    snap(True, 3)
    dl.arc([90, 45, 390, 135], 0, 360, fill=(210, 228, 248, 255), width=4)
    snap(False, 3)  # hide sketch layer!

    # 3. Flat Base Colors underneath lineart
    df = ImageDraw.Draw(flats, "RGBA")
    df.ellipse([185, 205, 295, 335], fill=(232, 196, 190, 255))
    snap(False, 3)
    df.polygon([(235, 120), (130, 200), (125, 345), (345, 345), (330, 190)], fill=(96, 140, 212, 255))
    snap(False, 3)
    df.polygon([(155, 410), (335, 410), (385, 640), (105, 640)], fill=(238, 242, 250, 255))
    snap(False, 3)

    # 4. Shading (Multiply) + Rim Light (Add/Screen)
    dsh = ImageDraw.Draw(shadow, "RGBA")
    dsh.polygon([(240, 205), (295, 210), (285, 305), (240, 338)], fill=(120, 95, 145, 110))
    snap(False, 4)
    dr = ImageDraw.Draw(rim, "RGBA")
    dr.ellipse([105, 95, 415, 490], outline=(80, 195, 245, 90), width=8)
    snap(False, 6)

    pathlib.Path(out_mp4).parent.mkdir(parents=True, exist_ok=True)
    imageio.mimsave(out_mp4, frames, fps=12, codec="libx264")
    final = Image.alpha_composite(Image.alpha_composite(bg, flats), Image.alpha_composite(shadow, Image.alpha_composite(lineart, rim)))
    final.save(out_png)

if __name__ == "__main__":
    generate_ibispaint_speedpaint(
        "renders/benchmarks/2026-12-08/ibispaint_speedpaint(2026-12-08).mp4",
        "renders/benchmarks/2026-12-08/ibispaint_final(2026-12-08).png",
    )
