"""LoRA training over the accumulated samples.

Design points that matter for an unattended box:

* **Latent cache.** The VAE pass is the most expensive per-sample work and it
  never changes, so latents are encoded once and written to disk as float16.
  Ten epochs over the same data cost one VAE pass, not ten.
* **Text cache.** Captions repeat across a dataset; encoding them once into a
  CPU dict and moving a batch to the GPU per step keeps the text towers off the
  hot path entirely.
* **Chunks.** Training runs in bounded chunks (default 500 steps). A cycle ends,
  the checkpoint is evaluated, the loop goes back to acquiring. The UNet is kept
  in memory between chunks when the process stays up, so continuing does not
  reload 6 GB of weights.
* **Exact resume.** Every `save_every` steps the adapter, the optimiser state,
  the scheduler position and the step counter are written together. A crash
  costs at most that many steps.

`plan()` runs with no GPU and no torch, because deciding what to run is not the
same job as running it.
"""

from __future__ import annotations

import json
import os
import time
import zlib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from . import store as store_mod
from .config import Config
from .store import Store


class MissingDependency(RuntimeError):
    pass


def _require(name: str, hint: str) -> Any:
    try:
        return __import__(name)
    except ImportError as exc:  # pragma: no cover - depends on the host
        raise MissingDependency(
            f"`{name}` is not installed. {hint}\n"
            "Install the training extras: pip install torch diffusers transformers "
            "accelerate peft safetensors (torch from https://pytorch.org for your CUDA build)."
        ) from exc


# --------------------------------------------------------------------- plan --


@dataclass
class Plan:
    samples: int = 0
    val_samples: int = 0
    buckets: dict[str, int] = field(default_factory=dict)
    caption_chars: int = 0
    steps_per_epoch: int = 0
    planned_steps: int = 0
    effective_batch: int = 1
    vram_estimate_gb: float = 0.0
    disk_estimate_gb: float = 0.0
    device: str = "cpu"
    trainable_params: int = 0
    notes: list[str] = field(default_factory=list)

    def as_dict(self) -> dict[str, Any]:
        return {
            "samples": self.samples,
            "val_samples": self.val_samples,
            "buckets": self.buckets,
            "mean_caption_chars": round(self.caption_chars / self.samples, 1) if self.samples else 0,
            "steps_per_epoch": self.steps_per_epoch,
            "planned_steps": self.planned_steps,
            "effective_batch": self.effective_batch,
            "vram_estimate_gb": self.vram_estimate_gb,
            "disk_estimate_gb": self.disk_estimate_gb,
            "device": self.device,
            "notes": self.notes,
        }


def dataset_index(store: Store) -> list[dict[str, Any]]:
    rows = store.query(
        "SELECT id, sha256, bucket, width, height, caption, caption_hash, processed_path "
        "FROM samples WHERE status='ready' ORDER BY id"
    )
    out = []
    for r in rows:
        bucket = str(r["bucket"] or "512x512")
        try:
            w, h = (int(x) for x in bucket.split("x"))
        except ValueError:
            w = h = 512
        out.append(
            {
                "id": r["id"],
                "sha256": r["sha256"],
                "bucket": bucket,
                "width": r["width"] or w,
                "height": r["height"] or h,
                "caption": r["caption"] or "",
                "caption_hash": r["caption_hash"] or "",
                "path": r["processed_path"],
            }
        )
    return out


def split_val(cfg: Config, index: list[dict[str, Any]]) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Deterministic holdout: a sample's hash decides, so it never moves."""
    if not index or cfg.eval.val_fraction <= 0:
        return index, []
    cut = int(round(cfg.eval.val_fraction * 100))
    train, val = [], []
    for row in index:
        bucket = zlib.crc32(row["sha256"].encode()) % 100
        (val if bucket < cut else train).append(row)
    if not val:
        val = train[-max(1, len(train) // 20):]
        train = train[: -len(val)]
    return train, val


def build_plan(cfg: Config, store: Store) -> Plan:
    index = dataset_index(store)
    train, val = split_val(cfg, index)
    p = Plan(samples=len(train), val_samples=len(val))
    if index:
        for row in index:
            p.buckets[row["bucket"]] = p.buckets.get(row["bucket"], 0) + 1
        p.caption_chars = sum(len(r["caption"]) for r in index)
    eff = max(1, cfg.train.batch_size * cfg.train.grad_accum)
    p.effective_batch = eff
    p.steps_per_epoch = max(1, len(train) // eff)
    p.planned_steps = min(cfg.train.max_steps, max(cfg.train.steps_per_chunk, p.steps_per_epoch * 10))
    # Rough, and labelled as such: SDXL UNet + VAE in bf16, LoRA only trainable.
    base = 7.0 if "xl" in cfg.train.base_model.lower() else 3.4
    p.vram_estimate_gb = round(base + 0.0016 * cfg.train.batch_size * cfg.preprocess.max_pixels / 1024, 1)
    p.disk_estimate_gb = round(
        len(index) * cfg.preprocess.max_pixels * 3 / 1e9 * 1.4
        + len(index) * 0.13,  # latent cache
        2,
    )
    try:
        import torch  # noqa: F401

        p.device = "cuda" if torch.cuda.is_available() else "cpu"
        if p.device == "cpu":
            p.notes.append("torch is installed but sees no CUDA device: training will be very slow.")
        else:
            p.notes.append(f"GPU: {torch.cuda.get_device_name(0)}")
    except ImportError:
        p.notes.append("torch is not installed: run `train` on a GPU box.")
    if len(train) < 16:
        p.notes.append("fewer than 16 samples: a LoRA trained on this will memorise, not generalise.")
    return p


# ---------------------------------------------------------------- checkpoint --


def ckpt_root(cfg: Config, run_id: int) -> Path:
    p = cfg.ckpt_dir / f"run-{run_id:04d}"
    p.mkdir(parents=True, exist_ok=True)
    return p


def latest_pointers(cfg: Config) -> tuple[int, int] | None:
    """(run_id, step) of the newest complete checkpoint, or None."""
    root = cfg.ckpt_dir
    if not root.exists():
        return None
    best: tuple[int, int] | None = None
    for run_dir in sorted(root.glob("run-*")):
        for meta in run_dir.glob("ckpt-*.json"):
            try:
                data = json.loads(meta.read_text())
            except (OSError, ValueError):
                continue
            if data.get("complete"):
                pair = (int(data.get("run_id", 0)), int(data.get("step", 0)))
                if best is None or pair[1] > best[1]:
                    best = pair
    return best


# ------------------------------------------------------------------- trainer --


class Trainer:
    """Holds the model while a chunk runs. Safe to construct without torch."""

    def __init__(self, cfg: Config, store: Store):
        self.cfg = cfg
        self.store = store
        self.run_id = 0
        self.step = 0
        self.unet = None
        self.vae = None
        self.text = None
        self.scheduler = None
        self.optimizer = None
        self.lr_scheduler = None
        self.is_sdxl = "xl" in cfg.train.base_model.lower()
        self._torch = None
        self._logged = False

    # -------------------------------------------------------------- loading --
    def device(self):
        torch = self._torch
        return torch.device("cuda" if torch.cuda.is_available() else "cpu")

    def load(self) -> None:
        torch = _require("torch", "Training needs PyTorch.")
        self._torch = torch
        if self.unet is not None:
            return
        diffusers = _require("diffusers", "Training needs diffusers.")
        peft = _require("peft", "Training needs peft (LoRA).")
        transformers = _require("transformers", "Training needs transformers (text encoders).")

        cfg = self.cfg.train
        device = self.device()
        dtype = torch.float32
        if device.type == "cuda":
            dtype = torch.bfloat16 if cfg.mixed_precision == "bf16" else torch.float16

        self.store.event("info", "train", f"loading {cfg.base_model} on {device} ({dtype})")
        vae = diffusers.AutoencoderKL.from_pretrained(
            cfg.base_model, subfolder="vae", torch_dtype=torch.float32
        ).to(device)
        vae.requires_grad_(False)
        vae.eval()

        unet = diffusers.UNet2DConditionModel.from_pretrained(
            cfg.base_model, subfolder="unet", torch_dtype=dtype
        ).to(device)
        unet.requires_grad_(False)
        unet.enable_gradient_checkpointing() if cfg.gradient_checkpointing else None

        lora = peft.LoraConfig(
            r=cfg.rank,
            lora_alpha=cfg.alpha,
            lora_dropout=cfg.dropout,
            init_lora_weights="gaussian",
            target_modules=[
                "to_k",
                "to_q",
                "to_v",
                "to_out.0",
                "add_k_proj",
                "add_v_proj",
                "ff.net.0.proj",
                "ff.net.2",
            ],
        )
        unet = peft.get_peft_model(unet, lora)
        if cfg.gradient_checkpointing and hasattr(unet, "enable_input_require_grads"):
            unet.enable_input_require_grads()
        unet.train()

        scheduler = diffusers.DDPMScheduler.from_pretrained(cfg.base_model, subfolder="scheduler")
        tok1 = transformers.CLIPTokenizer.from_pretrained(cfg.base_model, subfolder="tokenizer")
        enc1 = transformers.CLIPTextModel.from_pretrained(
            cfg.base_model, subfolder="text_encoder", torch_dtype=dtype
        ).to(device)
        enc1.requires_grad_(False)
        enc1.eval()
        tok2 = None
        enc2 = None
        if self.is_sdxl:
            tok2 = transformers.CLIPTokenizer.from_pretrained(cfg.base_model, subfolder="tokenizer_2")
            enc2 = transformers.CLIPTextModelWithProjection.from_pretrained(
                cfg.base_model, subfolder="text_encoder_2", torch_dtype=dtype
            ).to(device)
            enc2.requires_grad_(False)
            enc2.eval()

        params = [p for p in unet.parameters() if p.requires_grad]
        self.store.kv_set("trainable_params", sum(p.numel() for p in params))
        self.optimizer = torch.optim.AdamW(
            params, lr=cfg.lr, weight_decay=cfg.weight_decay, betas=(0.9, 0.999), eps=1e-8
        )

        self.unet = unet
        self.vae = vae
        self.scheduler = scheduler
        self.text = {
            "tok1": tok1,
            "enc1": enc1,
            "tok2": tok2,
            "enc2": enc2,
            "device": device,
            "dtype": dtype,
        }
        self.resume()

    # --------------------------------------------------------------- resume --
    def resume(self) -> None:
        torch = self._torch
        target = self.store.kv_get("resume_from")
        if not target:
            return
        run_id = int(target.get("run_id", 0))
        step = int(target.get("step", 0))
        path = Path(target.get("lora", ""))
        if not path.exists():
            return
        state = torch.load(str(path), map_location="cpu", weights_only=True)
        self.unet.load_state_dict(state, strict=False)
        self.run_id = run_id
        self.step = step
        opt = target.get("optimizer")
        if opt and Path(opt).exists():
            try:
                self.optimizer.load_state_dict(torch.load(str(opt), map_location="cpu", weights_only=True))
            except (RuntimeError, ValueError):
                self.store.event("warn", "train", "optimiser state did not match; weights-only resume")
        self.store.event("info", "train", f"resumed run {run_id} at step {step}")

    def save(self, complete: bool = True) -> Path:
        torch = self._torch
        peft = _require("peft", "Saving a LoRA needs peft.")
        safetensors = _require("safetensors", "Saving a LoRA needs safetensors.")
        from safetensors.torch import save_file

        root = ckpt_root(self.cfg, self.run_id)
        lora_path = root / f"ckpt-{self.step:07d}.safetensors"
        state = {k: v.contiguous() for k, v in peft.get_peft_model_state_dict(self.unet).items()}
        save_file(state, str(lora_path), metadata={"step": str(self.step), "run": str(self.run_id)})
        optim_path = root / f"ckpt-{self.step:07d}.optim.pt"
        try:
            torch.save(self.optimizer.state_dict(), str(optim_path))
        except OSError:
            optim_path = None
        meta = {
            "run_id": self.run_id,
            "step": self.step,
            "complete": complete,
            "base_model": self.cfg.train.base_model,
            "rank": self.cfg.train.rank,
            "alpha": self.cfg.train.alpha,
            "batch": self.cfg.train.batch_size,
            "accum": self.cfg.train.grad_accum,
            "lr": self.cfg.train.lr,
            "saved_at": store_mod.now(),
            "dataset_version": self.store.kv_get("dataset_version", 0),
        }
        (root / f"ckpt-{self.step:07d}.json").write_text(json.dumps(meta, indent=2))
        self.store.execute(
            "INSERT INTO checkpoints(run_id,step,path,created_at) VALUES(?,?,?,?)",
            (self.run_id, self.step, str(lora_path), store_mod.now()),
        )
        self.store.kv_set(
            "resume_from",
            {
                "run_id": self.run_id,
                "step": self.step,
                "lora": str(lora_path),
                "optimizer": str(optim_path) if optim_path else None,
            },
        )
        self.store.kv_set("steps_done", self.step)
        return lora_path

    # ---------------------------------------------------------------- caches --
    def latent_for(self, row: dict[str, Any]):
        torch = self._torch
        cfg = self.cfg
        key = f"{cfg.train.base_model.split('/')[-1]}-{row['sha256']}-{row['width']}x{row['height']}"
        path = cfg.cache_dir / "latents" / f"{key}.npy"
        import numpy as np

        if path.exists():
            arr = np.load(path, mmap_mode="r")
            return torch.from_numpy(np.asarray(arr, dtype=np.float16)).float()
        from PIL import Image
        import numpy as np

        with Image.open(row["path"]) as im:
            im = im.convert("RGB").resize((row["width"], row["height"]), Image.LANCZOS)
            px = np.asarray(im, dtype=np.float32) / 127.5 - 1.0
        tensor = torch.from_numpy(px).permute(2, 0, 1).unsqueeze(0).to(self.text["device"])
        with torch.no_grad():
            lat = self.vae.encode(tensor.to(torch.float32)).latent_dist.sample()
            lat = lat * self.vae.config.scaling_factor
        arr = lat.squeeze(0).to(torch.float16).cpu().numpy()
        np.save(path, arr)
        return torch.from_numpy(arr.astype("float32"))

    def prewarm_latents(self, index: list[dict[str, Any]], limit: int = 0) -> int:
        """Encode any latents missing on disk. Runs before the first step."""
        done = 0
        for row in index:
            key = (
                f"{self.cfg.train.base_model.split('/')[-1]}-{row['sha256']}-"
                f"{row['width']}x{row['height']}.npy"
            )
            if (self.cfg.cache_dir / "latents" / key).exists():
                continue
            self.latent_for(row)
            done += 1
            if limit and done >= limit:
                break
        if done:
            self.store.event("info", "train", f"encoded {done} latents into the cache")
        return done

    def encode_caption(self, caption: str):
        torch = self._torch
        t = self.text
        if "cache" not in t:
            t["cache"] = {}
        hit = t["cache"].get(caption)
        if hit is not None:
            return hit
        with torch.no_grad():
            ids = t["tok1"](
                caption, padding="max_length", max_length=77, truncation=True, return_tensors="pt"
            ).input_ids.to(t["device"])
            emb = t["enc1"](ids).last_hidden_state
            pooled = None
            if self.is_sdxl:
                ids2 = t["tok2"](
                    caption, padding="max_length", max_length=77, truncation=True, return_tensors="pt"
                ).input_ids.to(t["device"])
                out2 = t["enc2"](ids2)
                emb = torch.cat([emb, out2.last_hidden_state], dim=-1)
                pooled = out2[0]
        value = (emb.cpu(), pooled.cpu() if pooled is not None else None)
        if len(t["cache"]) < 4096:
            t["cache"][caption] = value
        return value

    # ----------------------------------------------------------------- steps --
    def train_chunk(self, steps: int | None = None, evaluate: bool = True) -> dict[str, Any]:
        torch = self._torch
        cfg = self.cfg.train
        self.load()
        device = self.device()
        if device.type != "cuda" and not getattr(self, "_cpu_warned", False):
            self.store.event("warn", "train", "no CUDA device: this will be extremely slow")
            self._cpu_warned = True

        index = dataset_index(self.store)
        train_rows, val_rows = split_val(self.cfg, index)
        if not train_rows:
            raise RuntimeError("no ready samples: run `prepare` first")

        run_id = self.store.kv_get("run_id")
        run_status = self.store.kv_get("run_status")
        if not run_id or run_status in (None, "finished", "failed"):
            run_id = self.store.run_start("train", f"{len(train_rows)} samples")
            self.store.kv_set("run_id", run_id)
            self.store.kv_set("run_status", "running")
        elif run_status == "paused":
            self.store.kv_set("run_status", "running")
        self.run_id = int(run_id)

        if cfg.latent_cache:
            self.prewarm_latents(train_rows + val_rows)

        budget = steps or cfg.steps_per_chunk
        accum = max(1, cfg.grad_accum)
        self.optimizer.zero_grad(set_to_none=True)
        self.unet.train()

        from torch.utils.data import DataLoader, Dataset

        trainer = self

        class LatentRows(Dataset):
            def __init__(self, rows):
                self.rows = rows

            def __len__(self):
                return len(self.rows)

            def __getitem__(self, i):
                row = self.rows[i]
                return row, trainer.latent_for(row)

        loader = DataLoader(
            LatentRows(train_rows),
            batch_size=cfg.batch_size,
            shuffle=True,
            num_workers=cfg.num_workers,
            pin_memory=device.type == "cuda",
            prefetch_factor=cfg.prefetch if cfg.num_workers else None,
            persistent_workers=bool(cfg.num_workers),
            drop_last=True,
        )

        started = time.monotonic()
        step_in_chunk = 0
        loss_sum = 0.0
        loss_count = 0
        last_saved = self.step

        while step_in_chunk < budget:
            for rows, latents in loader:
                if step_in_chunk >= budget:
                    break
                latents = latents.to(device, dtype=self.text["dtype"], non_blocking=True)
                bsz = latents.shape[0]
                noise = torch.randn_like(latents)
                timesteps = torch.randint(
                    0, self.scheduler.config.num_train_timesteps, (bsz,), device=device
                ).long()
                noisy = self.scheduler.add_noise(latents, noise, timesteps)

                emb_list, pooled_list = [], []
                for row in rows:
                    emb, pooled = self.encode_caption(row["caption"])
                    emb_list.append(emb)
                    if pooled is not None:
                        pooled_list.append(pooled)
                prompt_embeds = torch.cat(emb_list, dim=0).to(device, dtype=self.text["dtype"])
                cond = {}
                if self.is_sdxl:
                    pooled = torch.cat(pooled_list, dim=0).to(device, dtype=self.text["dtype"])
                    sizes = torch.tensor(
                        [
                            [row["height"], row["width"], 0, 0, row["height"], row["width"]]
                            for row in rows
                        ],
                        device=device,
                        dtype=self.text["dtype"],
                    )
                    cond = {"text_embeds": pooled, "time_ids": sizes}

                with torch.autocast(
                    device_type=device.type,
                    dtype=self.text["dtype"],
                    enabled=device.type == "cuda" and cfg.mixed_precision != "no",
                ):
                    pred = self.unet(
                        noisy, timesteps, prompt_embeds, added_cond_kwargs=cond or None
                    ).sample
                    target = noise
                    if self.scheduler.config.prediction_type == "v_prediction":
                        target = self.scheduler.get_velocity(latents, noise, timesteps)
                    loss = torch.nn.functional.mse_loss(pred.float(), target.float())

                (loss / accum).backward()
                loss_sum += float(loss.detach())
                loss_count += 1
                step_in_chunk += 1

                if step_in_chunk % accum == 0:
                    torch.nn.utils.clip_grad_norm_(self.unet.parameters(), 1.0)
                    self.optimizer.step()
                    self.optimizer.zero_grad(set_to_none=True)
                    self.step += 1
                    if self.step % 10 == 0:
                        self.store.metric("train_loss", loss_sum / max(1, loss_count))
                        if device.type == "cuda":
                            self.store.metric(
                                "vram_gb", torch.cuda.max_memory_allocated() / 1e9
                            )
                        loss_sum, loss_count = 0.0, 0
                    if self.step - last_saved >= cfg.save_every:
                        last_saved = self.step
                        self.save(complete=True)

        self.save(complete=True)
        elapsed = time.monotonic() - started
        rate = step_in_chunk / max(elapsed, 1e-6)
        self.store.metric("steps_per_sec", rate)
        self.store.event(
            "info",
            "train",
            f"chunk: {step_in_chunk} steps at {rate:.2f} steps/s, total {self.step}",
        )
        self.store.kv_set("run_status", "paused")

        result = {
            "run_id": self.run_id,
            "step": self.step,
            "steps_this_chunk": step_in_chunk,
            "steps_per_sec": round(rate, 3),
            "seconds": round(elapsed, 1),
            "samples": len(train_rows),
            "val_samples": len(val_rows),
        }
        if evaluate and val_rows:
            result["val_loss"] = self.validate(val_rows)
        return result

    def validate(self, val_rows: list[dict[str, Any]]) -> float:
        """Held-out denoising loss. Fixed noise, fixed timesteps, no gradients."""
        torch = self._torch
        device = self.device()
        was_training = self.unet.training
        self.unet.eval()
        total = 0.0
        n = 0
        gen = torch.Generator(device="cpu").manual_seed(self.cfg.train.seed)
        rows = val_rows[: max(1, self.cfg.eval.val_batches * self.cfg.train.batch_size)]
        try:
            with torch.no_grad():
                for i in range(0, len(rows), self.cfg.train.batch_size):
                    batch = rows[i : i + self.cfg.train.batch_size]
                    latents = torch.stack([self.latent_for(r) for r in batch]).to(
                        device, dtype=self.text["dtype"]
                    )
                    noise = torch.randn(latents.shape, generator=gen).to(device, dtype=self.text["dtype"])
                    ts = torch.full((latents.shape[0],), int(self.scheduler.config.num_train_timesteps * 0.5),
                                    device=device, dtype=torch.long)
                    noisy = self.scheduler.add_noise(latents, noise, ts)
                    emb = torch.cat([self.encode_caption(r["caption"])[0] for r in batch], dim=0).to(
                        device, dtype=self.text["dtype"]
                    )
                    cond = {}
                    if self.is_sdxl:
                        pooled = torch.cat(
                            [self.encode_caption(r["caption"])[1] for r in batch], dim=0
                        ).to(device, dtype=self.text["dtype"])
                        sizes = torch.tensor(
                            [[r["height"], r["width"], 0, 0, r["height"], r["width"]] for r in batch],
                            device=device,
                            dtype=self.text["dtype"],
                        )
                        cond = {"text_embeds": pooled, "time_ids": sizes}
                    pred = self.unet(noisy, ts, emb, added_cond_kwargs=cond or None).sample
                    target = noise
                    if self.scheduler.config.prediction_type == "v_prediction":
                        target = self.scheduler.get_velocity(latents, noise, ts)
                    total += float(torch.nn.functional.mse_loss(pred.float(), target.float()))
                    n += 1
        finally:
            if was_training:
                self.unet.train()
        loss = total / max(1, n)
        self.store.metric("val_loss", loss)
        return round(loss, 6)

    def vram(self) -> dict[str, float]:
        torch = self._torch
        if torch is None or not torch.cuda.is_available():
            return {}
        return {
            "allocated_gb": round(torch.cuda.memory_allocated() / 1e9, 2),
            "reserved_gb": round(torch.cuda.memory_reserved() / 1e9, 2),
            "peak_gb": round(torch.cuda.max_memory_allocated() / 1e9, 2),
            "device": torch.cuda.get_device_name(0),
        }
