# @author: zqouva/makellik/sacredludt/anthropophagomania
# @description: custom python ctypes wrapper around c++20 libviscera.so
# @purpose: let python orchestrate prompts while c++20 executes all art math & rasterization
# @timestamp: 2026-12-08

import ctypes, pathlib
import numpy as np

_LIB_PATH = pathlib.Path(__file__).resolve().parent.parent / "cpp" / "libviscera.so"
_lib = ctypes.CDLL(str(_LIB_PATH))

_lib.viscera_canvas_new.argtypes = [ctypes.c_int, ctypes.c_int]
_lib.viscera_canvas_new.restype = ctypes.c_void_p
_lib.viscera_canvas_free.argtypes = [ctypes.c_void_p]
_lib.viscera_fill_circle.argtypes = [
    ctypes.c_void_p, ctypes.c_float, ctypes.c_float, ctypes.c_float,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
]
_lib.viscera_finish_aces.argtypes = [ctypes.c_void_p, ctypes.c_float]
_lib.viscera_canvas_rgb.argtypes = [ctypes.c_void_p]
_lib.viscera_canvas_rgb.restype = ctypes.POINTER(ctypes.c_float)
_lib.viscera_draw_cubic.argtypes = [
    ctypes.c_void_p,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
]
_lib.viscera_fill_shaded_ellipse.argtypes = [
    ctypes.c_void_p,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
]
_lib.viscera_fill_poly.argtypes = [
    ctypes.c_void_p,
    ctypes.POINTER(ctypes.c_float), ctypes.POINTER(ctypes.c_float), ctypes.c_int,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
]
_lib.viscera_draw_anime_eye.argtypes = [
    ctypes.c_void_p,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
    ctypes.c_float, ctypes.c_float, ctypes.c_float,
]
_lib.viscera_ink_stroke.argtypes = [
    ctypes.c_void_p,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
]
_lib.viscera_diffusion_refine.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_float]
_lib.viscera_smudge_stroke.argtypes = [
    ctypes.c_void_p,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
    ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
    ctypes.c_float, ctypes.c_float,
]
_lib.viscera_sharpen.argtypes = [ctypes.c_void_p, ctypes.c_float]

class VisceraCanvas:
    def __init__(self, w: int, h: int):
        self.w, self.h = w, h
        self._ptr = _lib.viscera_canvas_new(w, h)

    def fill_circle(self, cx: float, cy: float, r: float, rgb, a: float = 1.0):
        _lib.viscera_fill_circle(self._ptr, cx, cy, r, rgb[0], rgb[1], rgb[2], a)

    def draw_cubic(self, p0, p1, p2, p3, radius: float, rgb, a: float = 1.0):
        _lib.viscera_draw_cubic(
            self._ptr, p0[0], p0[1], p1[0], p1[1], p2[0], p2[1], p3[0], p3[1],
            radius, rgb[0], rgb[1], rgb[2], a
        )

    def fill_shaded_ellipse(self, cx: float, cy: float, rx: float, ry: float, rgb, a: float = 1.0):
        _lib.viscera_fill_shaded_ellipse(self._ptr, cx, cy, rx, ry, rgb[0], rgb[1], rgb[2], a)

    def fill_poly(self, pts, rgb, a: float = 1.0):
        n = len(pts)
        xs = (ctypes.c_float * n)(*[p[0] for p in pts])
        ys = (ctypes.c_float * n)(*[p[1] for p in pts])
        _lib.viscera_fill_poly(self._ptr, xs, ys, n, rgb[0], rgb[1], rgb[2], a)

    def draw_anime_eye(self, cx: float, cy: float, rx: float, ry: float, iris_rgb):
        _lib.viscera_draw_anime_eye(self._ptr, cx, cy, rx, ry, iris_rgb[0], iris_rgb[1], iris_rgb[2])

    def ink_stroke(self, p0, p1, p2, p3, radius: float, hardness: float, rgb, a: float = 1.0):
        _lib.viscera_ink_stroke(
            self._ptr, p0[0], p0[1], p1[0], p1[1], p2[0], p2[1], p3[0], p3[1],
            radius, hardness, rgb[0], rgb[1], rgb[2], a
        )

    def diffusion_refine(self, steps: int = 3, sigma_color: float = 0.08):
        _lib.viscera_diffusion_refine(self._ptr, steps, sigma_color)

    def smudge_stroke(self, p0, p1, p2, p3, radius: float, pickup: float = 0.25):
        _lib.viscera_smudge_stroke(
            self._ptr, p0[0], p0[1], p1[0], p1[1], p2[0], p2[1], p3[0], p3[1],
            radius, pickup
        )

    def sharpen(self, amount: float = 0.35):
        _lib.viscera_sharpen(self._ptr, amount)

    def finish_aces(self, tooth: float = 0.015):
        _lib.viscera_finish_aces(self._ptr, tooth)

    def to_numpy(self) -> np.ndarray:
        ptr = _lib.viscera_canvas_rgb(self._ptr)
        arr = np.ctypeslib.as_array(ptr, shape=(self.h, self.w, 3))
        return (np.clip(arr, 0.0, 1.0) * 255).astype(np.uint8)

    def __del__(self):
        if getattr(self, "_ptr", None):
            _lib.viscera_canvas_free(self._ptr)
            self._ptr = None
