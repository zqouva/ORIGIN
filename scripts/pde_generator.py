# @author: zqouva/makellik/sacredludt/anthropophagomania
# @description: oklab spectral + curl-noise + perona-malik shock + gray-scott pyramid engine
# @purpose: non-neural pde image synthesis from prompt hash without geometric primitives
# @timestamp: 2026-12-08

import hashlib, pathlib
import numpy as np
from PIL import Image

def prompt_params(prompt: str):
    h = hashlib.sha256(prompt.encode()).digest()
    rng = np.random.default_rng(int.from_bytes(h[:8], "little"))
    f = 0.025 + 0.035 * (h[8] / 255.0)
    k = 0.052 + 0.015 * (h[9] / 255.0)
    alpha = 1.2 + 0.6 * (h[10] / 255.0)
    return rng, f, k, alpha

def spectral_init(h: int, w: int, alpha: float, rng) -> np.ndarray:
    fy = np.fft.fftfreq(h)[:, None]
    fx = np.fft.fftfreq(w)[None, :]
    freq = np.sqrt(fx * fx + fy * fy) + 1e-3
    amp = 1.0 / (freq ** alpha)
    out = np.zeros((h, w, 3), dtype=np.float32)
    for c in range(3):
        phase = rng.uniform(-np.pi, np.pi, (h, w))
        spec = amp * np.exp(1j * phase)
        field = np.fft.ifft2(spec).real
        field = (field - field.mean()) / (field.std() + 1e-6)
        out[..., c] = field
    out[..., 0] = np.clip(0.58 + 0.18 * out[..., 0], 0.05, 0.95)
    out[..., 1] = np.clip(0.08 * out[..., 1], -0.25, 0.25)
    out[..., 2] = np.clip(0.08 * out[..., 2], -0.25, 0.25)
    return out

def curl_advect(u: np.ndarray, dt: float, rng) -> np.ndarray:
    h, w, _ = u.shape
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    psi = np.sin(x * 0.04 + rng.uniform(0, 6.28)) * np.cos(y * 0.04 + rng.uniform(0, 6.28))
    vy, vx = np.gradient(psi)
    sx = np.clip((x - dt * 18.0 * vx).astype(np.int32), 0, w - 1)
    sy = np.clip((y + dt * 18.0 * vy).astype(np.int32), 0, h - 1)
    return u[sy, sx]

def perona_malik_shock(u: np.ndarray, dt: float, k_edge: float, dt_shock: float) -> np.ndarray:
    for c in range(3):
        ch = u[..., c]
        dN = np.roll(ch, -1, 0) - ch
        dS = np.roll(ch, 1, 0) - ch
        dW = np.roll(ch, -1, 1) - ch
        dE = np.roll(ch, 1, 1) - ch
        invk2 = -1.0 / (k_edge * k_edge + 1e-6)
        cN, cS = np.exp(dN * dN * invk2), np.exp(dS * dS * invk2)
        cW, cE = np.exp(dW * dW * invk2), np.exp(dE * dE * invk2)
        lap = dN + dS + dW + dE
        grad = np.sqrt(0.25 * ((dE - dW) ** 2 + (dS - dN) ** 2))
        u[..., c] = ch + dt * (cN * dN + cS * dS + cW * dW + cE * dE) - dt_shock * np.sign(lap) * grad
    return u

def oklab_to_srgb(u: np.ndarray) -> np.ndarray:
    L, a, b = u[..., 0], u[..., 1], u[..., 2]
    l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    r = +4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s
    g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s
    bl = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s
    rgb = np.stack([r, g, bl], axis=-1)
    return (np.clip(rgb, 0.0, 1.0) * 255).astype(np.uint8)

def generate(prompt: str, out_path: str):
    rng, f, k, alpha = prompt_params(prompt)
    u = spectral_init(64, 64, alpha, rng)
    for _ in range(40):
        u = curl_advect(u, 0.15, rng)
        u = perona_malik_shock(u, 0.15, 0.08, 0.03)
    for size in (128, 256, 512):
        # 2x upsample + 15% spectral noise
        u = np.repeat(np.repeat(u, 2, axis=0), 2, axis=1)
        u += 0.15 * (spectral_init(size, size, alpha, rng) - 0.5)
        for _ in range(25):
            u = perona_malik_shock(u, 0.12, 0.04, 0.04)
    Image.fromarray(oklab_to_srgb(u)).save(out_path)
    print("wrote", out_path)

if __name__ == "__main__":
    generate("veil girl with blue tiger, moonlight, sharp ink", "renders/benchmarks/2026-12-08/pde_oklab_bench(2026-12-08).png")
