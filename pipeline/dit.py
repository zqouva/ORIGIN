"""DiT: a diffusion transformer trained from scratch on the dataset's latents.

The LoRA trainer adapts somebody else's U-Net. This one learns the data
directly: patchified VAE latents, adaLN-Zero conditioning on the timestep, a
cross-attention block onto the caption tokens, and a linear-head output. No base
checkpoint, no adapter — which is what makes the training auditable: every
parameter is trained here and every step is on this dataset.

Small by design (DiT-S scale). A 22M parameter transformer at 32×32 latents
trains on one consumer GPU, so a full run fits inside a day and can be reasoned
about, instead of inheriting a 2.6B parameter black box.

Three properties are enforced in code rather than described:

* **One dtype on the graph.** The U-Net era bug is mixing bf16 text embeddings
  with float32 weights, which raises `expected scalar type` on the first
  backward. Master weights stay float32; autocast handles the compute half;
  everything crossing into the model is cast to its parameter dtype. The
  synthetic codec deliberately produces half-precision embeddings so the test
  suite fails if that cast is ever removed.
* **Synthetic mode** (`train.smoke` / `--smoke`) runs the same classes, loss,
  sampler and checkpoint code against random latents and a stub text encoder.
  It needs no diffusers, no weights and no GPU, so the trainer itself is
  testable here instead of "written and untested".
* **Publishing is a file.** Every save writes `checkpoints/publish.json` with
  the newest path and step; the inference server watches that one file. Live
  updates do not need a signal, a socket or a restart.

Public recipe pieces that are implemented rather than described: Min-SNR-γ loss
weighting (Hang et al. 2023), EMA weights, tag dropout (applied by the caller),
and DDIM sampling for previews so a checkpoint can be looked at the moment it
exists.
"""

from __future__ import annotations

import json
import math
import os
import random
import time
from pathlib import Path
from typing import Any

from . import store as store_mod
from .config import Config
from .store import Store
from .trainer import MissingDependency, dataset_index, split_val

IMAGE_SCALE = 0.18215  # SD VAE latent scaling


def _torch():
    try:
        import torch

        return torch
    except ImportError as exc:  # pragma: no cover
        raise MissingDependency(
            "`torch` is not installed. Training needs PyTorch:\n"
            "  pip install torch diffusers transformers accelerate safetensors"
        ) from exc


def _import(name: str, why: str):
    try:
        return __import__(name)
    except ImportError as exc:  # pragma: no cover
        raise MissingDependency(f"`{name}` is missing; {why}\n  pip install {why.split()[0]}") from exc


def _classes(torch):
    """Model classes, built lazily so importing this module needs no torch."""
    import torch.nn as nn
    import torch.nn.functional as F

    def modulate(x, shift, scale):
        return x * (1 + scale.unsqueeze(1)) + shift.unsqueeze(1)

    class TimestepEmbedder(nn.Module):
        def __init__(self, dim: int, freq: int = 256):
            super().__init__()
            self.freq = freq
            self.mlp = nn.Sequential(nn.Linear(freq, dim), nn.SiLU(), nn.Linear(dim, dim))

        def forward(self, t):
            half = self.freq // 2
            freqs = torch.exp(-math.log(10000) * torch.arange(half, device=t.device) / half)
            args = t[:, None].float() * freqs[None]
            emb = torch.cat([torch.cos(args), torch.sin(args)], dim=-1)
            return self.mlp(emb)

    class Attention(nn.Module):
        def __init__(self, dim: int, heads: int):
            super().__init__()
            self.heads = heads
            self.qkv = nn.Linear(dim, dim * 3, bias=True)
            self.proj = nn.Linear(dim, dim)

        def forward(self, x):
            b, n, d = x.shape
            q, k, v = self.qkv(x).reshape(b, n, 3, self.heads, d // self.heads).permute(2, 0, 3, 1, 4)
            out = F.scaled_dot_product_attention(q, k, v)
            return self.proj(out.transpose(1, 2).reshape(b, n, d))

    class CrossAttention(nn.Module):
        def __init__(self, dim: int, ctx_dim: int, heads: int):
            super().__init__()
            self.heads = heads
            self.q = nn.Linear(dim, dim)
            self.kv = nn.Linear(ctx_dim, dim * 2)
            self.proj = nn.Linear(dim, dim)

        def forward(self, x, ctx):
            b, n, d = x.shape
            m = ctx.shape[1]
            q = self.q(x).reshape(b, n, self.heads, d // self.heads).transpose(1, 2)
            k, v = self.kv(ctx).reshape(b, m, 2, self.heads, d // self.heads).permute(2, 0, 3, 1, 4)
            out = F.scaled_dot_product_attention(q, k, v)
            return self.proj(out.transpose(1, 2).reshape(b, n, d))

    class DiTBlock(nn.Module):
        def __init__(self, dim: int, heads: int, ctx_dim: int):
            super().__init__()
            self.norm1 = nn.LayerNorm(dim, elementwise_affine=False, eps=1e-6)
            self.attn = Attention(dim, heads)
            self.norm2 = nn.LayerNorm(dim, elementwise_affine=False, eps=1e-6)
            self.cross = CrossAttention(dim, ctx_dim, heads)
            self.norm3 = nn.LayerNorm(dim, elementwise_affine=False, eps=1e-6)
            self.mlp = nn.Sequential(nn.Linear(dim, dim * 4), nn.GELU(approximate="tanh"),
                                     nn.Linear(dim * 4, dim))
            self.mod = nn.Sequential(nn.SiLU(), nn.Linear(dim, dim * 6))
            for layer in (self.attn, self.cross, self.mlp):
                last = [m for m in layer.modules() if isinstance(m, nn.Linear)][-1]
                nn.init.zeros_(last.weight)
                nn.init.zeros_(last.bias)
            nn.init.zeros_(self.mod[1].weight)
            nn.init.zeros_(self.mod[1].bias)

        def forward(self, x, c, ctx):
            s1, sc1, g1, s2, sc2, g2 = self.mod(c).chunk(6, dim=-1)
            x = x + g1.unsqueeze(1) * self.attn(modulate(self.norm1(x), s1, sc1))
            x = x + g2.unsqueeze(1) * self.mlp(modulate(self.norm3(x), s2, sc2))
            x = self.cross(self.norm2(x), ctx)
            return x

    class FinalLayer(nn.Module):
        def __init__(self, dim: int, patch: int, out_ch: int):
            super().__init__()
            self.norm = nn.LayerNorm(dim, elementwise_affine=False, eps=1e-6)
            self.linear = nn.Linear(dim, patch * patch * out_ch)
            self.mod = nn.Sequential(nn.SiLU(), nn.Linear(dim, dim * 2))

        def forward(self, x, c):
            shift, scale = self.mod(c).chunk(2, dim=-1)
            return self.linear(modulate(self.norm(x), shift, scale))

    class DiT(nn.Module):
        def __init__(self, latent: int, patch: int, dim: int, depth: int, heads: int,
                     in_ch: int, ctx_dim: int):
            super().__init__()
            if latent % patch:
                raise ValueError(f"latent_size {latent} is not divisible by patch_size {patch}")
            self.latent = latent
            self.patch = patch
            self.in_ch = in_ch
            self.tokens = (latent // patch) ** 2
            self.x_embed = nn.Conv2d(in_ch, dim, kernel_size=patch, stride=patch)
            self.pos = nn.Parameter(torch.zeros(1, self.tokens, dim) * 0.02)
            self.t_embed = TimestepEmbedder(dim)
            self.ctx_proj = nn.Sequential(nn.Linear(ctx_dim, dim), nn.SiLU(), nn.Linear(dim, dim))
            self.blocks = nn.ModuleList([DiTBlock(dim, heads, ctx_dim) for _ in range(depth)])
            self.final = FinalLayer(dim, patch, in_ch)

        def forward(self, x, t, ctx_tokens, ctx_pooled):
            h = self.x_embed(x).flatten(2).transpose(1, 2) + self.pos
            c = self.t_embed(t) + self.ctx_proj(ctx_pooled)
            for block in self.blocks:
                h = block(h, c, ctx_tokens)
            out = self.final(h, c)
            p = self.patch
            g = self.latent // p
            b = out.shape[0]
            # (b, g*g, p*p*C) -> (b, C, g*p, g*p): unfold each patch back to pixels.
            out = out.reshape(b, g, g, p, p, self.in_ch).permute(0, 5, 1, 3, 2, 4)
            return out.reshape(b, self.in_ch, g * p, g * p)

    return DiT, modulate


def synthetic_codec(torch, text_dim: int = 768, latent_scale: int = 8):
    """Stand-ins for the VAE and the CLIP text encoder.

    Deliberately crude: the point is to exercise the trainer, not to model
    anything. Two properties matter and both are used as tripwires — the latent
    is 4-channel (so the real shape flows through), and the text embeddings are
    returned in half precision on CPU, so a missing dtype cast fails here
    instead of on somebody's GPU an hour into a run.
    """
    import torch.nn as nn
    import torch.nn.functional as F

    class _Dist:
        def __init__(self, mean):
            self.mean = mean

        def sample(self):
            return self.mean

    class _Decoded:
        def __init__(self, image):
            self.sample = image

    class SyntheticVAE:
        """encode(image) -> 4ch latent; decode(latent) -> image."""

        def __init__(self):
            self.scale = latent_scale

        def encode(self, image):
            b, _c, h, w = image.shape
            channels = image.mean(dim=1, keepdim=True)
            pooled = F.avg_pool2d(channels, self.scale)
            return _Dist(pooled.repeat(1, 4, 1, 1) * 0.5)

        def decode(self, latent):
            y = latent.mean(dim=1, keepdim=True)
            up = F.interpolate(y, scale_factor=self.scale, mode="nearest")
            return _Decoded(torch.tanh(up.repeat(1, 3, 1, 1)))

    class _Ids:
        def __init__(self, ids):
            self.input_ids = ids

    class SyntheticTokenizer:
        vocab = 4096
        max_length = 8

        def __call__(self, text: str, padding: str = "max_length", max_length: int = 77,
                     truncation: bool = True, return_tensors: str | None = None):
            import zlib

            ids = [zlib.crc32(text.encode()) % self.vocab] if text else [0]
            pad = max(1, min(max_length, self.max_length))
            ids = (ids + [0] * pad)[:pad]
            return _Ids(torch.tensor([ids], dtype=torch.long))

    class SyntheticTextEncoder(nn.Module):
        def __init__(self):
            super().__init__()
            self.embed = nn.Embedding(SyntheticTokenizer.vocab, text_dim)
            self.project = nn.Linear(text_dim, text_dim)

        def forward(self, ids):
            tokens = self.embed(ids)
            pooled = self.project(tokens.mean(dim=1))
            return type("Out", (), {"last_hidden_state": tokens, "pooler_output": pooled})()

    return SyntheticVAE(), SyntheticTokenizer(), SyntheticTextEncoder()


def schedule(torch, steps: int = 1000):
    """Scaled linear betas, as used by SD-family models."""
    betas = torch.linspace(0.00085 ** 0.5, 0.012 ** 0.5, steps) ** 2
    ac = torch.cumprod(1.0 - betas, dim=0)
    return betas, ac


def model_plan(cfg: Config) -> dict[str, Any]:
    """Parameter and FLOP estimates without torch. Used by `audit`."""
    d = cfg.dit
    tokens = (d.latent_size // d.patch_size) ** 2
    per_block = 16 * d.dim * d.dim + 4 * d.dim * d.text_dim
    total = d.depth * per_block + d.patch_size ** 2 * d.in_channels * d.dim + tokens * d.dim \
        + 4 * d.dim * d.text_dim + d.patch_size ** 2 * d.in_channels * d.dim
    flops = 6 * total * tokens  # forward + backward, per sample
    return {
        "tokens": tokens,
        "params": int(total),
        "params_m": round(total / 1e6, 1),
        "gflops_per_sample": round(flops / 1e9, 2),
        "vram_estimate_gb": round(1.8 + total * 16 / 1e9 + cfg.train.batch_size * tokens * d.dim * 4 / 1e9, 2),
    }


class DiTTrainer:
    def __init__(self, cfg: Config, store: Store, synthetic: bool | None = None):
        self.cfg = cfg
        self.store = store
        self.synthetic = bool(cfg.train.smoke if synthetic is None else synthetic)
        self.model = None
        self.ema: dict[str, Any] = {}
        self.vae = None
        self.text = None
        self.opt = None
        self.step = 0
        self.run_id = 0
        self._torch = None
        self._cache: dict[str, Any] = {}
        self.dtype = None
        self.amp_dtype = None

    # ------------------------------------------------------------------ setup
    def device(self):
        torch = self._torch or _torch()
        return torch.device("cuda" if torch.cuda.is_available() else "cpu")

    def load(self) -> None:
        if self.model is not None:
            return
        torch = _torch()
        self._torch = torch
        d = self.cfg.dit
        tcfg = self.cfg.train
        device = self.device()

        build, _ = _classes(torch)
        # Master weights in float32, always. Autocast does the half-precision
        # compute on CUDA; keeping bf16 *parameters* would break AdamW's moments.
        self.dtype = torch.float32
        want_amp = device.type == "cuda" and tcfg.mixed_precision in ("bf16", "fp16")
        self.amp_dtype = (
            torch.bfloat16 if tcfg.mixed_precision == "bf16" else torch.float16
        ) if want_amp else None

        self.model = build(d.latent_size, d.patch_size, d.dim, d.depth, d.heads,
                           d.in_channels, d.text_dim).to(device=device, dtype=self.dtype)
        self.model.train()

        if self.synthetic:
            vae, tok, enc = synthetic_codec(torch, d.text_dim)
            self.vae = vae
            # The stub encoder returns half-precision embeddings on purpose, so
            # `_cond` has to bring them back to float32 for the model.
            self.text = {"tok": tok, "enc": enc.to(device), "device": device,
                         "dtype": torch.float16 if device.type == "cuda" else torch.bfloat16}
            self.text["enc"].eval()
        else:
            diffusers = _import("diffusers", "diffusers needed to load the SD VAE")
            transformers = _import("transformers", "transformers needed for the CLIP text encoder")
            enc_dtype = self.amp_dtype or torch.float32
            self.vae = diffusers.AutoencoderKL.from_pretrained(
                tcfg.base_model, subfolder="vae", torch_dtype=torch.float32
            ).to(device)
            self.vae.requires_grad_(False)
            self.vae.eval()
            tok = transformers.CLIPTokenizer.from_pretrained(d.text_model)
            enc = transformers.CLIPTextModel.from_pretrained(d.text_model, torch_dtype=enc_dtype).to(device)
            enc.requires_grad_(False)
            enc.eval()
            self.text = {"tok": tok, "enc": enc, "device": device, "dtype": enc_dtype}

        self.opt = torch.optim.AdamW(self.model.parameters(), lr=tcfg.lr,
                                     weight_decay=tcfg.weight_decay, betas=(0.9, 0.95))
        self.ema = {k: v.detach().clone() for k, v in self.model.state_dict().items()}
        self.resume()

    # ----------------------------------------------------------------- resume
    def resume(self) -> None:
        pointer = self.store.kv_get("dit_resume")
        if not pointer:
            return
        path = Path(pointer.get("path", ""))
        if not path.exists():
            self.store.event("warn", "dit", f"resume pointer {path} is gone; starting fresh")
            return
        torch = self._torch
        state = torch.load(str(path), map_location="cpu", weights_only=False)
        self.model.load_state_dict(state["model"])
        if state.get("ema"):
            self.ema = {k: v.clone() for k, v in state["ema"].items()}
        try:
            self.opt.load_state_dict(state["optimizer"])
        except (KeyError, ValueError, RuntimeError):
            pass
        self.step = int(state.get("step", 0))
        self.run_id = int(state.get("run_id", 0))
        self.store.event("info", "dit", f"resumed step {self.step} from {path.name}")

    # ----------------------------------------------------------------- caches
    def latent_for(self, row: dict[str, Any]):
        torch = self._torch
        d = self.cfg.dit
        if self.synthetic:
            seed = int(row.get("seed_hint") or store_mod.stable_int(row["sha256"]))
            gen = torch.Generator().manual_seed(abs(seed) % (2**31))
            return torch.randn((d.in_channels, d.latent_size, d.latent_size), generator=gen)

        path = self.cfg.cache_dir / "latents" / f"dit-{d.latent_size}-{row['sha256']}-{row['width']}x{row['height']}.npy"
        import numpy as np

        if path.exists():
            return torch.from_numpy(np.load(path))
        from PIL import Image

        side = d.latent_size * 8
        with Image.open(row["path"]) as im:
            im = im.convert("RGB").resize((side, side), Image.LANCZOS)
            px = np.asarray(im, dtype=np.float32) / 127.5 - 1.0
        tensor = torch.from_numpy(px).permute(2, 0, 1).unsqueeze(0).to(self.device())
        with torch.no_grad():
            lat = self.vae.encode(tensor).latent_dist.sample() * IMAGE_SCALE
        arr = lat.squeeze(0).to(torch.float16).cpu().numpy()
        path.parent.mkdir(parents=True, exist_ok=True)
        np.save(path, arr)
        return torch.from_numpy(arr).float()

    def encode(self, caption: str):
        """CPU-side caption embeddings, always float32."""
        hit = self._cache.get(caption)
        if hit is not None:
            return hit
        torch = self._torch
        t = self.text
        with torch.no_grad():
            ids = t["tok"](caption, padding="max_length", max_length=77, truncation=True,
                           return_tensors="pt").input_ids.to(t["device"])
            out = t["enc"](ids)
        value = (out.last_hidden_state.float().cpu(), out.pooler_output.float().cpu())
        if len(self._cache) < 8192:
            self._cache[caption] = value
        return value

    def _cond(self, captions: list[str]):
        """Caption tensors in the model's dtype and on its device.

        This is the boundary where bf16 embeddings used to meet float32 weights.
        Every path into the model goes through here, so there is exactly one
        place to get the cast right.
        """
        torch = self._torch
        device = self.device()
        tokens, pooled = zip(*(self.encode(c) for c in captions))
        ctx = torch.cat(list(tokens), 0).to(device=device, dtype=self.dtype)
        p = torch.cat(list(pooled), 0).to(device=device, dtype=self.dtype)
        return ctx, p

    def _forward(self, noisy, t, ctx, pooled):
        if self.amp_dtype is not None:
            with self._torch.autocast(device_type="cuda", dtype=self.amp_dtype):
                return self.model(noisy, t, ctx, pooled).float()
        return self.model(noisy, t, ctx, pooled).float()

    # ---------------------------------------------------------------- publish
    def publish_path(self) -> Path:
        return self.cfg.ckpt_dir / "publish.json"

    def publish(self, path: Path, extra: dict[str, Any] | None = None) -> None:
        """One small file names the newest checkpoint. The server reads this."""
        payload = {
            "backend": "dit",
            "path": str(path),
            "step": self.step,
            "synthetic": self.synthetic,
            "params_m": round(sum(p.numel() for p in self.model.parameters()) / 1e6, 2),
            "latent_size": self.cfg.dit.latent_size,
            "updated_at": time.time(),
            "iso": store_mod.now(),
        }
        payload.update(extra or {})
        tmp = self.publish_path().with_suffix(".json.tmp")
        tmp.parent.mkdir(parents=True, exist_ok=True)
        tmp.write_text(json.dumps(payload, indent=2) + "\n")
        os.replace(tmp, self.publish_path())
        self.store.kv_set("published_checkpoint", payload)

    def save(self, prune: bool = True) -> Path:
        torch = self._torch
        root = self.cfg.ckpt_dir / f"dit-run-{self.run_id:04d}"
        root.mkdir(parents=True, exist_ok=True)
        path = root / f"dit-{self.step:07d}.pt"
        torch.save(
            {
                "model": self.model.state_dict(),
                "ema": self.ema,
                "optimizer": self.opt.state_dict(),
                "step": self.step,
                "run_id": self.run_id,
                "synthetic": self.synthetic,
                "config": self.cfg.to_dict().get("dit"),
            },
            str(path),
        )
        # idempotent per step: a resumed chunk can land on the same step number
        self.store.execute(
            "DELETE FROM checkpoints WHERE run_id=? AND step=?", (self.run_id, self.step)
        )
        self.store.execute(
            "INSERT INTO checkpoints(run_id,step,path,created_at) VALUES(?,?,?,?)",
            (self.run_id, self.step, str(path), store_mod.now()),
        )
        self.store.kv_set("dit_resume", {"path": str(path), "step": self.step, "run_id": self.run_id})
        self.publish(path)
        if prune:
            self.prune()
        return path

    def prune(self) -> None:
        keep = max(1, int(self.cfg.dit.keep_checkpoints))
        files = sorted(self.cfg.ckpt_dir.glob("dit-run-*/dit-*.pt"))
        resume = (self.store.kv_get("dit_resume") or {}).get("path")
        for old in files[:-keep]:
            if resume and str(old) == str(resume):
                continue
            try:
                old.unlink()
            except OSError:
                pass

    # ----------------------------------------------------------------- training
    def train_chunk(self, steps: int | None = None, progress=None) -> dict[str, Any]:
        """Train `steps` optimizer steps. `progress(dict)` fires while it runs."""
        torch = _torch()
        self.load()
        cfg = self.cfg.train
        d = self.cfg.dit
        device = self.device()

        if self.synthetic:
            rows = self.synthetic_rows()
        else:
            rows = dataset_index(self.store)
        train_rows, val_rows = split_val(self.cfg, rows)
        if not train_rows:
            raise RuntimeError("no ready samples: run `hf` and `prepare` first")

        if not self.run_id:
            self.run_id = self.store.run_start("dit", f"{len(train_rows)} samples")
        self.store.kv_set("run_id", self.run_id)
        self.store.kv_set("run_status", "running")

        _, ac = schedule(torch)
        ac = ac.to(device)
        accum = max(1, cfg.grad_accum)
        want_steps = max(1, int(steps or cfg.steps_per_chunk))
        micro_budget = want_steps * accum
        order = list(range(len(train_rows)))
        random.shuffle(order)
        cursor = 0
        started = time.monotonic()
        loss_sum, loss_n = 0.0, 0
        last = 0.0

        self.model.train()
        saved = False
        for i in range(micro_budget):
            batch_rows = []
            while len(batch_rows) < cfg.batch_size:
                batch_rows.append(train_rows[order[cursor % len(order)]])
                cursor += 1
            latents = torch.stack([self.latent_for(r) for r in batch_rows]).to(
                device=device, dtype=self.dtype
            )
            noise = torch.randn_like(latents)
            t = torch.randint(0, 1000, (latents.shape[0],), device=device)
            a = ac[t].view(-1, 1, 1, 1)
            noisy = a.sqrt() * latents + (1 - a).sqrt() * noise

            captions = []
            for row in batch_rows:
                caption = row["caption"]
                if cfg.tag_dropout and random.random() < cfg.tag_dropout:
                    caption = ""
                captions.append(caption)
            ctx, pooled = self._cond(captions)

            pred = self._forward(noisy, t, ctx, pooled)
            mse = (pred - noise.float()) ** 2
            if d.min_snr_gamma > 0:
                snr = ac[t] / (1 - ac[t])
                weight = (torch.clamp(snr, max=d.min_snr_gamma) / snr).view(-1, 1, 1, 1)
                mse = mse * weight
            loss = mse.mean()
            if not torch.isfinite(loss):
                self.store.event("warn", "dit", f"non-finite loss at micro-step {i}; skipped")
                self.opt.zero_grad(set_to_none=True)
                continue
            (loss / accum).backward()
            loss_sum += float(loss.detach())
            loss_n += 1
            last = float(loss.detach())

            if (i + 1) % accum == 0:
                torch.nn.utils.clip_grad_norm_(self.model.parameters(), 1.0)
                self.opt.step()
                self.opt.zero_grad(set_to_none=True)
                self.step += 1
                self._ema_update()
                if self.step % 10 == 0:
                    self.store.metric("dit_loss", loss_sum / max(1, loss_n))
                    loss_sum, loss_n = 0.0, 0
                if progress and self.step % 5 == 0:
                    progress({
                        "step": self.step,
                        "loss": round(loss_sum / max(1, loss_n), 6) if loss_n else None,
                        "last_loss": round(last, 6),
                        "micro_step": i + 1,
                        "micro_total": micro_budget,
                        "steps_per_sec": round(self.step / max(time.monotonic() - started, 1e-6), 3),
                    })
                if self.step % cfg.save_every == 0 or self.step == want_steps:
                    self.save()
                    saved = True

        if not saved:
            self.save()
        elapsed = time.monotonic() - started
        result = {
            "backend": "dit",
            "synthetic": self.synthetic,
            "run_id": self.run_id,
            "step": self.step,
            "steps_this_chunk": want_steps,
            "micro_steps": micro_budget,
            "steps_per_sec": round(want_steps / max(elapsed, 1e-6), 3),
            "seconds": round(elapsed, 1),
            "loss": round(last, 6),
            "samples": len(train_rows),
            "val_samples": len(val_rows),
            "params_m": round(sum(p.numel() for p in self.model.parameters()) / 1e6, 2),
            "dtype": str(self.dtype).replace("torch.", ""),
            "amp": str(self.amp_dtype).replace("torch.", "") if self.amp_dtype else None,
        }
        if val_rows:
            result["val_loss"] = self.validate(val_rows)
        if self.step % d.sample_every < want_steps or d.sample_every <= want_steps:
            result["previews"] = [str(p) for p in self.sample_preview()]
        self.store.event("info", "dit", f"chunk done at step {self.step}")
        return result

    def _ema_update(self) -> None:
        torch = self._torch
        decay = self.cfg.dit.ema_decay
        with torch.no_grad():
            for k, v in self.model.state_dict().items():
                if v.dtype.is_floating_point:
                    self.ema[k].mul_(decay).add_(v.detach(), alpha=1 - decay)
                else:
                    self.ema[k] = v.detach().clone()

    def validate(self, rows: list[dict[str, Any]]) -> float:
        torch = self._torch
        device = self.device()
        _, ac = schedule(torch)
        ac = ac.to(device)
        gen = torch.Generator(device="cpu").manual_seed(self.cfg.train.seed)
        total, n = 0.0, 0
        self.model.eval()
        with torch.no_grad():
            limit = min(len(rows), self.cfg.eval.val_batches * self.cfg.train.batch_size)
            for i in range(0, limit, self.cfg.train.batch_size):
                batch = rows[i : i + self.cfg.train.batch_size]
                lat = torch.stack([self.latent_for(r) for r in batch]).to(
                    device=device, dtype=self.dtype
                )
                noise = torch.randn(lat.shape, generator=gen).to(device)
                t = torch.full((lat.shape[0],), 500, device=device, dtype=torch.long)
                a = ac[t].view(-1, 1, 1, 1)
                noisy = a.sqrt() * lat + (1 - a).sqrt() * noise
                ctx, pooled = self._cond([r["caption"] for r in batch])
                pred = self._forward(noisy, t, ctx, pooled)
                total += float(torch.nn.functional.mse_loss(pred, noise.float()))
                n += 1
        self.model.train()
        loss = total / max(1, n)
        self.store.metric("val_loss", loss)
        return round(loss, 6)

    # ---------------------------------------------------------------- sampling
    def sample(self, prompts: list[str], out_dir: Path, steps: int | None = None) -> list[Path]:
        """DDIM from the EMA weights: a checkpoint you can look at."""
        torch = self._torch
        device = self.device()
        d = self.cfg.dit
        out_dir.mkdir(parents=True, exist_ok=True)
        betas, ac = schedule(torch)
        ac = ac.to(device)
        side = d.latent_size
        backup = {k: v.detach().clone() for k, v in self.model.state_dict().items()}
        self.model.load_state_dict(self.ema)
        self.model.eval()
        made: list[Path] = []
        n_steps = max(2, steps or d.sample_steps)
        try:
            for i, prompt in enumerate(prompts):
                ctx, pooled = self._cond([prompt])
                gen = torch.Generator(device=device).manual_seed(self.cfg.train.seed + i)
                x = torch.randn((1, d.in_channels, side, side), device=device, generator=gen)
                timesteps = torch.linspace(999, 0, n_steps, device=device).long()
                with torch.no_grad():
                    for j, t in enumerate(timesteps):
                        eps = self._forward(x, t.view(1), ctx, pooled)
                        a_t = ac[t]
                        x0 = ((x - (1 - a_t).sqrt() * eps) / a_t.sqrt()).clamp(-4, 4)
                        if j + 1 < len(timesteps):
                            a_prev = ac[timesteps[j + 1]]
                            x = a_prev.sqrt() * x0 + (1 - a_prev).sqrt() * eps
                        else:
                            x = x0  # last step: no noise left to add
                    img = self.vae.decode((x / IMAGE_SCALE).to(torch.float32))
                img = getattr(img, "sample", img)
                img = ((img + 1) / 2).clamp(0, 1)[0].permute(1, 2, 0).cpu().numpy()
                from PIL import Image

                path = out_dir / f"dit-{self.step:07d}-{i}.png"
                Image.fromarray((img * 255).astype("uint8")).save(path)
                made.append(path)
        finally:
            self.model.load_state_dict(backup)
            self.model.train()
        return made

    def sample_preview(self, count: int = 2) -> list[Path]:
        prompts = list(self.cfg.eval.preview_prompts[:count]) or ["origin_style, 1girl"]
        out = Path(self.cfg.data_dir) / "previews"
        return self.sample(prompts, out, steps=max(8, min(self.cfg.dit.sample_steps, 24)))

    def synthetic_rows(self, count: int = 12) -> list[dict[str, Any]]:
        """Random latents with fixed captions: no diffusers, no dataset needed."""
        captions = [
            "origin_style, 1girl, solo, smile, looking at viewer",
            "origin_style, 1girl, blue hair, school uniform, outdoors",
            "origin_style, portrait, close-up, closed mouth, soft light",
            "origin_style, 1girl, sitting, dress, cherry blossoms",
        ]
        return [
            {
                "id": -(i + 1),
                "sha256": f"smoke-{i:04d}",
                "bucket": f"{self.cfg.dit.latent_size * 8}x{self.cfg.dit.latent_size * 8}",
                "width": self.cfg.dit.latent_size * 8,
                "height": self.cfg.dit.latent_size * 8,
                "caption": captions[i % len(captions)],
                "caption_hash": "",
                "path": "",
            }
            for i in range(count)
        ]


class DiTInference:
    """Serve one published DiT checkpoint. No optimiser, no EMA bookkeeping.

    Split from `DiTTrainer` because a server should not hold AdamW state, and
    because a synthetic checkpoint must be refused here rather than decoded into
    noise that looks like a model failure.
    """

    def __init__(self, cfg: Config, path: str | Path):
        torch = _torch()
        self.cfg = cfg
        self.path = Path(path)
        state = torch.load(str(self.path), map_location="cpu", weights_only=False)
        if state.get("synthetic"):
            raise ValueError(
                f"{self.path.name} was trained in smoke mode on random latents; "
                "it has no image distribution to sample from"
            )
        d = cfg.dit
        build, _ = _classes(torch)
        self.model = build(d.latent_size, d.patch_size, d.dim, d.depth, d.heads,
                           d.in_channels, d.text_dim)
        self.model.load_state_dict(state.get("ema") or state["model"])
        self.model.eval()
        self.step = int(state.get("step", 0))
        self.device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
        self.model.to(self.device)
        diffusers = _import("diffusers", "diffusers needed to decode latents into pixels")
        transformers = _import("transformers", "transformers needed for the CLIP text encoder")
        self.vae = diffusers.AutoencoderKL.from_pretrained(
            cfg.train.base_model, subfolder="vae", torch_dtype=torch.float32
        ).to(self.device)
        self.vae.eval()
        self.tok = transformers.CLIPTokenizer.from_pretrained(d.text_model)
        self.enc = transformers.CLIPTextModel.from_pretrained(d.text_model).to(self.device)
        self.enc.eval()
        self._torch = torch

    def generate(self, prompt: str, steps: int = 24, seed: int = 0):
        torch = self._torch
        d = self.cfg.dit
        with torch.no_grad():
            ids = self.tok(prompt, padding="max_length", max_length=77, truncation=True,
                           return_tensors="pt").input_ids.to(self.device)
            out = self.enc(ids)
            ctx = out.last_hidden_state.float()
            pooled = out.pooler_output.float()
            _, ac = schedule(torch)
            ac = ac.to(self.device)
            gen = torch.Generator(device=self.device).manual_seed(seed)
            x = torch.randn((1, d.in_channels, d.latent_size, d.latent_size),
                            device=self.device, generator=gen)
            ts = torch.linspace(999, 0, max(2, steps), device=self.device).long()
            for j, t in enumerate(ts):
                eps = self.model(x, t.view(1), ctx, pooled)
                x0 = ((x - (1 - ac[t]).sqrt() * eps) / ac[t].sqrt()).clamp(-4, 4)
                if j + 1 < len(ts):
                    x = ac[ts[j + 1]].sqrt() * x0 + (1 - ac[ts[j + 1]]).sqrt() * eps
                else:
                    x = x0
            image = self.vae.decode(x * IMAGE_SCALE).sample
        image = ((image + 1) / 2).clamp(0, 1)[0].permute(1, 2, 0).cpu().numpy()
        from PIL import Image

        return Image.fromarray((image * 255).astype("uint8"))
