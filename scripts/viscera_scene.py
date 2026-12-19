# @author: zqouva/makellik/sacredludt/anthropophagomania
# @description: oklab guide scene v2 (soft-masked shading, curved locks, cat silhouette) + c++ pde renderer
# @purpose: give the pde score-pull a real painting to crystallise instead of flat polygons
# @timestamp: 2026-12-08

import ctypes, hashlib, math, pathlib, sys
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageChops

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
from context_ir import compile_ir
LIB = ROOT / "cpp" / "libpde.so"

# [`colour`]
def srgb_to_linear(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)

def rgb_to_oklab(rgb):
    r, g, b = [srgb_to_linear(rgb[..., i].astype(np.float32)) for i in range(3)]
    l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b
    m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b
    s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b
    l_, m_, s_ = np.cbrt(l), np.cbrt(m), np.cbrt(s)
    return np.stack([
        0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
    ], axis=-1)

# [`mask_helpers`]
def mask(size, fn, blur=0):
    m = Image.new("L", size, 0)
    fn(ImageDraw.Draw(m))
    if blur:
        m = m.filter(ImageFilter.GaussianBlur(blur))
    return np.array(m, dtype=np.float32) / 255.0

def lambert(m, lx, ly, strength=0.45):
    h, w = m.shape
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    cx, cy = w * 0.5, h * 0.5
    nx, ny = (xx - cx) / max(w, 1), (yy - cy) / max(h, 1)
    nz = np.sqrt(np.clip(1.0 - nx * nx - ny * ny, 0.08, 1.0))
    ndl = nx * lx + ny * ly + nz * 0.9
    return 1.0 - strength * (1.0 - np.clip(ndl, 0.0, 1.0))

def rim(m, width=2):
    k = np.ones((width * 2 + 1, width * 2 + 1), np.uint8)
    mi = Image.fromarray((m * 255).astype(np.uint8))
    d = np.array(mi.filter(ImageFilter.MaxFilter(width * 2 + 1)), dtype=np.float32) / 255.0
    e = np.array(mi.filter(ImageFilter.MinFilter(width * 2 + 1)), dtype=np.float32) / 255.0
    return np.clip(d - e, 0, 1)

def comp(base, color, m, alpha=1.0, shade=None):
    rgb = np.array(color, dtype=np.float32) / 255.0
    a = (m * alpha)[..., None]
    if shade is not None:
        rgb = rgb * shade[..., None]
    return base * (1 - a) + np.clip(rgb, 0, 1) * a

# [`brush`]
def lock(d, pts, width, fill, taper=True):
    n = len(pts) - 1
    for i in range(n):
        p0, p1 = pts[i], pts[i + 1]
        w = width * (max(0.18, math.sin(math.pi * (i + 0.5) / n) ** 0.5) if taper else 1.0)
        d.line([p0, p1], fill=fill, width=max(1, int(round(w))), joint="curve")

def curve(p0, p1, p2, steps=24):
    return [((1 - t) ** 2 * p0[0] + 2 * (1 - t) * t * p1[0] + t * t * p2[0],
             (1 - t) ** 2 * p0[1] + 2 * (1 - t) * t * p1[1] + t * t * p2[1])
            for t in [i / steps for i in range(steps + 1)]]

# [`guide_v2`]
def guide(ir=None, w=480, h=640, S=2):
    W, H = w * S, h * S
    size = (W, H)
    ir = ir or compile_ir("veil girl with blue tiger, moonlight, ink, melancholy")
    PAL, MOOD_, SUBJ = ir["palette"], ir["mood"], ir["subject"]
    COMP = ir["companion"]
    def rgb255(c):
        return tuple(int(round(255 * v)) for v in c)
    KEY, RIM, BG = rgb255(PAL["key"]), rgb255(PAL["rim"]), PAL["bg"]
    HAIRC = rgb255(SUBJ["hair"])
    y, x = np.mgrid[0:H, 0:W].astype(np.float32) / float(H)
    bgv = np.array(BG, dtype=np.float32)
    ramp = (1.0 - y) ** 1.15
    base = np.stack([
        np.clip(bgv[0] + (0.10 + 0.18 * PAL["warmth"]) * ramp, 0, 1),
        np.clip(bgv[1] + (0.11 + 0.14 * PAL["warmth"]) * ramp, 0, 1),
        np.clip(bgv[2] + (0.13 + 0.06 * PAL["warmth"]) * ramp, 0, 1),
    ], axis=-1).astype(np.float32)

    glow = mask(size, lambda d: (
        d.ellipse([W*0.16, -H*0.06, W*0.90, H*0.52], fill=110),
        d.ellipse([W*0.26, H*0.02, W*0.78, H*0.42], fill=90)), blur=90 * S)
    base = comp(base, KEY, glow, 0.45 + 0.25 * PAL["warmth"])

    # ---- veil: soft cloth with folds ----
    veil = mask(size, lambda d: d.polygon(
        [(W*0.247, H*0.106), (W*0.548, H*0.098), (W*0.646, H*0.470),
         (W*0.612, H*0.700), (W*0.560, H*0.782), (W*0.420, H*0.806),
         (W*0.290, H*0.792), (W*0.222, H*0.706), (W*0.186, H*0.470)], fill=255), blur=3.5 * S)
    # hem break-up: folds pooling at the bottom
    hem = mask(size, lambda d: [d.arc([W*(0.20 + 0.055*i), H*0.700, W*(0.42 + 0.055*i), H*0.830],
                                     200, 340, fill=255, width=int(6*S)) for i in range(7)], blur=10 * S)
    fold = mask(size, lambda d: [d.line([(W*(0.30 + 0.045*i), H*0.11), (W*(0.28 + 0.045*i), H*0.80)],
                                        fill=255, width=int(7*S)) for i in range(6)], blur=9 * S)
    veil_shade = lambert(veil, -0.55, -0.62, 0.38) * (1.0 - 0.22 * fold) * (1.0 - 0.30 * hem)
    base = comp(base, (206, 220, 232), veil, 0.60, veil_shade)
    base = comp(base, RIM, rim(veil, int(2*S)), ir['lighting']['rim_strength'])

    # ---- torso under the veil ----
    body = mask(size, lambda d: d.polygon(
        [(W*0.252, H*0.372), (W*0.392, H*0.338), (W*0.470, H*0.392),
         (W*0.552, H*0.334), (W*0.632, H*0.376), (W*0.596, H*0.612),
         (W*0.522, H*0.640), (W*0.404, H*0.664), (W*0.300, H*0.640),
         (W*0.256, H*0.612)], fill=255), blur=2.5 * S)
    # arms hanging at her sides, collar, waist
    arms = mask(size, lambda d: (
        d.ellipse([W*0.232, H*0.372, W*0.300, H*0.700], fill=255),
        d.ellipse([W*0.594, H*0.368, W*0.664, H*0.700], fill=255)), blur=7 * S)
    collar = mask(size, lambda d: d.polygon(
        [(W*0.352, H*0.352), (W*0.400, H*0.418), (W*0.452, H*0.352),
         (W*0.470, H*0.392), (W*0.400, H*0.470), (W*0.332, H*0.390)], fill=255), blur=1.5 * S)
    waist = mask(size, lambda d: d.rectangle([W*0.240, H*0.660, W*0.640, H*0.812], fill=255), blur=16 * S)
    torso_shade = lambert(body, 0.55, 0.30, 0.26) * (1.0 - 0.26 * waist)
    legs = mask(size, lambda d: (
        d.polygon([(W*0.360, H*0.640), (W*0.446, H*0.640), (W*0.436, H*0.790), (W*0.372, H*0.790)], fill=255),
        d.polygon([(W*0.462, H*0.638), (W*0.546, H*0.634), (W*0.540, H*0.788), (W*0.472, H*0.788)], fill=255)), blur=6 * S)
    base = comp(base, (208, 216, 228), legs, 0.55, lambert(legs, 0.3, 0.5, 0.34))
    base = comp(base, (240, 244, 249), body, 1.0, torso_shade)
    base = comp(base, (250, 252, 255), arms, 0.95, lambert(arms, 0.7, 0.2, 0.30))
    base = comp(base, (176, 190, 206), collar, 0.85)
    sleeve = mask(size, lambda d: (
        d.line([(W*0.246, H*0.386), (W*0.238, H*0.690)], fill=255, width=int(9*S)),
        d.line([(W*0.622, H*0.380), (W*0.616, H*0.688)], fill=255, width=int(9*S))), blur=5 * S)
    base = comp(base, (150, 170, 192), sleeve, 0.45)

    # ---- neck + face (3/4 tilt) ----
    neck = mask(size, lambda d: d.polygon(
        [(W*0.352, H*0.296), (W*0.430, H*0.292), (W*0.424, H*0.356), (W*0.354, H*0.356)], fill=255), blur=S)
    base = comp(base, (222, 180, 162), neck, 1.0, lambert(neck, 0.3, 0.6, 0.42))
    jaw = [(0.302, 0.158), (0.452, 0.148), (0.512, 0.200), (0.514, 0.252),
           (0.488, 0.298), (0.434, 0.324), (0.374, 0.318), (0.324, 0.278), (0.298, 0.212)]
    face = mask(size, lambda d: d.polygon([(W*a, H*b) for a, b in jaw], fill=255), blur=1.6 * S)
    fshade = lambert(face, 0.62, 0.30, 0.30)
    cheek = mask(size, lambda d: d.ellipse([W*0.285, H*0.215, W*0.350, H*0.272], fill=70), blur=14 * S)
    fshade = fshade * (1.0 - 0.25 * cheek)
    base = comp(base, (247, 216, 198), face, 1.0, fshade)

    # ---- hair: crown + curved tapered locks ----
    crown = mask(size, lambda d: d.polygon(
        [(W*0.300, H*0.098), (W*0.330, H*0.070), (W*0.452, H*0.072),
         (W*0.512, H*0.118), (W*0.500, H*0.205), (W*0.300, H*0.208)], fill=255), blur=S)
    locks = Image.new("L", size, 0)
    ld = ImageDraw.Draw(locks)
    for i, (hx, depth, wdt) in enumerate([(0.300, 0.780, 15), (0.314, 0.690, 11),
                                          (0.330, 0.520, 8), (0.472, 0.720, 12),
                                          (0.490, 0.800, 15), (0.456, 0.470, 7)]):
        sway = 0.014 * math.sin(i * 1.9 + 0.4)
        pts = curve((W*hx, H*0.142), (W*(hx + sway), H*0.400),
                    (W*(hx + sway*2.2), H*depth), 30)
        lock(ld, pts, wdt * S, 255)
    lock_m = np.array(locks.filter(ImageFilter.GaussianBlur(1.2 * S)), dtype=np.float32) / 255.0
    hair_m = np.clip(np.maximum(crown, lock_m), 0, 1)
    hshade = lambert(hair_m, -0.5, -0.7, 0.35)
    base = comp(base, HAIRC, hair_m, 0.97, hshade)
    strand = Image.new("L", size, 0)
    sd = ImageDraw.Draw(strand)
    for i, (hx, depth) in enumerate([(0.304, 0.775), (0.318, 0.685), (0.334, 0.515),
                                     (0.476, 0.715), (0.494, 0.795), (0.460, 0.465)]):
        sway = 0.014 * math.sin(i * 1.9 + 0.4)
        pts = curve((W*(hx + 0.004), H*0.150), (W*(hx + sway + 0.003), H*0.410),
                    (W*(hx + sway*2.2 + 0.002), H*depth), 30)
        lock(sd, pts, 3.0 * S, 255)
    hair_hi = tuple(min(255, int(c * 1.75 + 60)) for c in HAIRC)
    base = comp(base, hair_hi, np.array(strand.filter(ImageFilter.GaussianBlur(S)), np.float32)/255.0, 0.55)

    # ---- blue tiger, crouched ----
    if COMP:
        tx, ty = (W*0.755 if COMP["position"] == "right" else W*0.245), H*(0.795 - COMP["scale"] * 0.36)
        cc, ce = rgb255(COMP["coat"]), rgb255(COMP["eye"])
        cs = COMP["scale"] / 0.42
    else:
        tx, ty, cc, ce, cs = -9999, -9999, (0, 0, 0), (0, 0, 0), 0.0
    body_m = mask(size, lambda d: d.ellipse([tx - W*0.115*cs, ty - H*0.045*cs, tx + W*0.115*cs, ty + H*0.190*cs], fill=255), blur=2 * S) if cs > 0 else np.zeros((H, W), np.float32)
    haunch = mask(size, lambda d: d.ellipse([tx - W*0.135*cs, ty + H*0.010*cs, tx - W*0.020*cs, ty + H*0.170*cs], fill=255), blur=6 * S) if cs > 0 else np.zeros((H, W), np.float32)
    body_hi = tuple(min(255, int(c * 1.30 + 16)) for c in cc)
    base = comp(base, cc, body_m, 1.0, lambert(body_m, -0.4, -0.62, 0.52))
    base = comp(base, RIM, rim(body_m, int(2*S)) * body_m, 0.30 * ir['lighting']['rim_strength'])
    belly = mask(size, lambda d: d.ellipse([tx - W*0.060, ty + H*0.020, tx + W*0.070, ty + H*0.180], fill=255), blur=14 * S)
    base = comp(base, body_hi, belly * body_m, 0.38)
    base = comp(base, tuple(int(c * 0.68) for c in cc), haunch, 0.45)
    head_m = mask(size, lambda d: d.ellipse([tx - W*0.062*cs, ty - H*0.195*cs, tx + W*0.088*cs, ty - H*0.010*cs], fill=255), blur=2 * S) if cs > 0 else np.zeros((H, W), np.float32)
    head_hi = tuple(min(255, int(c * 1.42 + 10)) for c in cc)
    base = comp(base, head_hi, head_m, 1.0, lambert(head_m, -0.3, -0.68, 0.44))
    base = comp(base, RIM, rim(head_m, int(2*S)) * head_m, 0.28 * ir['lighting']['rim_strength'])
    ears = mask(size, lambda d: (d.polygon([(tx - W*0.050, ty - H*0.170), (tx - W*0.090, ty - H*0.245), (tx - W*0.008, ty - H*0.182)], fill=255),
                                   d.polygon([(tx + W*0.076, ty - H*0.170), (tx + W*0.112, ty - H*0.242), (tx + W*0.036, ty - H*0.180)], fill=255)), blur=1.5 * S)
    base = comp(base, cc, ears, 1.0)
    stripes = Image.new("L", size, 0)
    st = ImageDraw.Draw(stripes)
    for k, sy in enumerate((-0.160, -0.126, -0.092, -0.058)):
        st.line([(tx - W*0.052 + k*W*0.006, ty + H*sy), (tx - W*0.088, ty + H*(sy + 0.014))], fill=255, width=int(5*S))
        st.line([(tx + W*0.078 - k*W*0.006, ty + H*sy), (tx + W*0.040, ty + H*(sy + 0.014))], fill=255, width=int(5*S))
    base = comp(base, (10, 30, 50), np.array(stripes.filter(ImageFilter.GaussianBlur(S)), np.float32)/255.0 * head_m, 0.85)
    eyes = mask(size, lambda d: (d.ellipse([tx - W*0.036, ty - H*0.116, tx - W*0.008, ty - H*0.088], fill=255),
                                 d.ellipse([tx + W*0.038, ty - H*0.116, tx + W*0.066, ty - H*0.088], fill=255)), blur=S)
    base = comp(base, ce, eyes, 1.0)
    base = comp(base, (255, 246, 214), mask(size, lambda d: d.ellipse([tx - W*0.008, ty - H*0.112, tx - W*0.002, ty - H*0.104], fill=255)), 0.9)
    tail = Image.new("L", size, 0)
    td = ImageDraw.Draw(tail)
    lock(td, curve((tx + W*0.100, ty + H*0.150), (tx + W*0.190, ty + H*0.120), (tx + W*0.170, ty - H*0.010), 30), 9 * S, 255)
    base = comp(base, (30, 84, 128), np.array(tail.filter(ImageFilter.GaussianBlur(1.5*S)), np.float32)/255.0, 1.0)

    # ---- contact shadow + face details + halo ----
    contact = mask(size, lambda d: d.ellipse([tx - W*0.16, ty + H*0.170, tx + W*0.16, ty + H*0.205], fill=255), blur=12 * S)
    base = base * (1.0 - 0.45 * contact[..., None])

    det = Image.new("L", size, 0)
    dd = ImageDraw.Draw(det)
    lock(dd, curve((W*0.330, H*0.222), (W*0.360, H*0.240), (W*0.398, H*0.220), 20), 3.6 * S, 255, taper=False)
    lock(dd, curve((W*0.322, H*0.196), (W*0.352, H*0.184), (W*0.402, H*0.194), 20), 2.4 * S, 255)
    dd.line([(W*0.404, H*0.248), (W*0.412, H*0.256)], fill=255, width=2 * S)
    lock(dd, curve((W*0.364, H*0.278), (W*0.382, H*0.286), (W*0.404, H*0.274), 20), 2.8 * S, 255, taper=False)
    base = comp(base, tuple(int(c * 0.45) for c in HAIRC), np.array(det.filter(ImageFilter.GaussianBlur(0.6 * S)), np.float32)/255.0, 0.9)

    halo = Image.new("L", size, 0)
    hd = ImageDraw.Draw(halo)
    for k in range(72 if ir['props']['halo'] else 0):
        a = k / 72 * math.tau
        cx, cy, rx, ry = W*0.395, H*0.062, W*0.215, H*0.040
        px, py = cx + rx*math.cos(a), cy + ry*math.sin(a)
        hd.line([(px, py), (px + 6*S*math.cos(a + 0.6), py + 6*S*math.sin(a + 0.6))], fill=200, width=2*S)
    base = comp(base, (232, 242, 250), np.array(halo.filter(ImageFilter.GaussianBlur(0.8*S)), np.float32)/255.0, 0.8)

    out = Image.fromarray((np.clip(base, 0, 1) * 255).astype(np.uint8))
    return out.resize((w, h), Image.Resampling.LANCZOS)

# [`pde_bridge`]
_lib = ctypes.CDLL(str(LIB)) if LIB.exists() else None

def render_pde(guide_rgb: np.ndarray, seed: int):
    if _lib is None:
        raise RuntimeError("cpp/libpde.so missing — build: g++ -std=c++20 -O3 -shared -fPIC cpp/pde_engine.cpp -o cpp/libpde.so")
    h, w, _ = guide_rgb.shape
    g = rgb_to_oklab(guide_rgb / 255.0).astype(np.float32)
    _lib.pde_render.argtypes = [ctypes.POINTER(ctypes.c_float), ctypes.c_int, ctypes.c_int,
                                ctypes.c_uint64, ctypes.POINTER(ctypes.c_int), ctypes.c_uint8]
    _lib.pde_render.restype = ctypes.c_void_p
    _lib.pde_bytes.argtypes = [ctypes.c_void_p]
    _lib.pde_bytes.restype = ctypes.POINTER(ctypes.c_uint8)
    _lib.pde_size.argtypes = [ctypes.c_void_p]
    _lib.pde_size.restype = ctypes.c_size_t
    _lib.pde_free.argtypes = [ctypes.c_void_p]
    handle = _lib.pde_render(g.ctypes.data_as(ctypes.POINTER(ctypes.c_float)), w, h,
                             ctypes.c_uint64(seed), (ctypes.c_int * 3)(int(seed) & 0x7FFFFFFF, w, h),
                             ctypes.c_uint8(1))
    if not handle:
        raise RuntimeError("pde_render returned null")
    n = _lib.pde_size(handle)
    buf = np.ctypeslib.as_array(_lib.pde_bytes(handle), shape=(n,)).copy()
    _lib.pde_free(handle)
    return buf[:h * w * 3].reshape(h, w, 3)

if __name__ == "__main__":
    out_dir = ROOT / "renders" / "benchmarks" / "2026-12-08"
    out_dir.mkdir(parents=True, exist_ok=True)
    prompt = "veil girl with blue tiger, moonlight, ink, melancholy"
    ir = compile_ir(prompt)
    g = np.array(guide(ir, 480, 640))
    Image.fromarray(g).save(out_dir / "veil_guide(2026-12-08).png")
    Image.fromarray(render_pde(g, ir["seed"])).save(out_dir / "veil_pde(2026-12-08).png")
    print("wrote veil_guide + veil_pde")
