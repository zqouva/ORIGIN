"""Checkpoint evaluation and promotion.

Two signals, in order of cost:

1. **Held-out denoising loss** — free once the model is in memory, and stable:
   fixed noise, fixed timestep, fixed holdout. It answers "is this checkpoint
   better at the thing it is trained on?".
2. **CLIP image-text score** — generates the preview prompts and measures how
   well the pictures match the words. Slower, and needs `transformers`, but it
   catches a model that lowers its loss while drifting off the captions.

The best checkpoint is a pointer, never a copy: `checkpoints/best.safetensors`
plus `best.json` say which step won and why, so the inference server can load
the winner without guessing.
"""

from __future__ import annotations

import json
import os
import shutil
from pathlib import Path
from typing import Any

from . import store as store_mod
from .config import Config
from .store import Store


def record(cfg: Config, store: Store, run_id: int, step: int, path: str,
           val_loss: float | None, clip: float | None) -> None:
    store.execute(
        "UPDATE checkpoints SET val_loss=COALESCE(?, val_loss), clip=COALESCE(?, clip) "
        "WHERE run_id=? AND step=?",
        (val_loss, clip, run_id, step),
    )


def _metric_value(cfg: Config, row: Any) -> float | None:
    metric = cfg.eval.metric
    if metric == "clip" or (metric == "auto" and row["clip"] is not None):
        return row["clip"]
    return -row["val_loss"] if row["val_loss"] is not None else None


def promote_best(cfg: Config, store: Store) -> dict[str, Any] | None:
    rows = store.query("SELECT * FROM checkpoints ORDER BY id")
    scored = [r for r in rows if _metric_value(cfg, r) is not None and Path(r["path"]).exists()]
    if not scored:
        return None
    best = max(scored, key=lambda r: _metric_value(cfg, r))
    store.execute("UPDATE checkpoints SET is_best=0")
    store.execute("UPDATE checkpoints SET is_best=1 WHERE id=?", (best["id"],))
    dest = cfg.ckpt_dir / "best.safetensors"
    shutil.copyfile(best["path"], dest)
    meta = {
        "step": best["step"],
        "run_id": best["run_id"],
        "val_loss": best["val_loss"],
        "clip": best["clip"],
        "source": best["path"],
        "metric": cfg.eval.metric,
        "chosen_at": store_mod.now(),
    }
    (cfg.ckpt_dir / "best.json").write_text(json.dumps(meta, indent=2))
    store.kv_set("best_checkpoint", meta)
    store.event(
        "info",
        "evaluate",
        f"best checkpoint: step {best['step']} "
        f"(val {best['val_loss']:.4f}, clip {best['clip'] or 0:.4f})",
    )
    return meta


def clip_score(images: list[Any], prompts: list[str]) -> float | None:
    """Mean cosine similarity between generated images and their prompts."""
    try:
        import torch
        from PIL import Image
        from transformers import CLIPModel, CLIPProcessor
    except ImportError:
        return None
    model_id = "openai/clip-vit-large-patch14"
    device = "cuda" if torch.cuda.is_available() else "cpu"
    model = CLIPModel.from_pretrained(model_id).to(device).eval()
    proc = CLIPProcessor.from_pretrained(model_id)
    scores = []
    with torch.no_grad():
        for img, prompt in zip(images, prompts):
            if not isinstance(img, Image.Image):
                img = Image.open(img).convert("RGB")
            batch = proc(text=[prompt], images=img, return_tensors="pt", padding=True).to(device)
            out = model(**batch)
            sim = torch.nn.functional.cosine_similarity(
                out.image_embeds, out.text_embeds
            ).item()
            scores.append(sim)
    del model
    if torch.cuda.is_available():
        torch.cuda.empty_cache()
    return round(sum(scores) / max(1, len(scores)), 5)


def previews(cfg: Config, lora: Path, out_dir: Path, seed: int = 0) -> list[Path]:
    """Render the fixed preview prompts from one checkpoint."""
    import torch
    from diffusers import StableDiffusionXLPipeline

    out_dir.mkdir(parents=True, exist_ok=True)
    is_sdxl = "xl" in cfg.train.base_model.lower()
    dtype = torch.float16 if torch.cuda.is_available() else torch.float32
    if is_sdxl:
        pipe = StableDiffusionXLPipeline.from_pretrained(
            cfg.train.base_model, torch_dtype=dtype, variant="fp16"
        )
    else:
        from diffusers import StableDiffusionPipeline

        pipe = StableDiffusionPipeline.from_pretrained(cfg.train.base_model, torch_dtype=dtype)
    pipe.to("cuda" if torch.cuda.is_available() else "cpu")
    pipe.load_lora_weights(str(lora))
    made: list[Path] = []
    for i, prompt in enumerate(cfg.eval.preview_prompts):
        gen = torch.Generator(device=pipe.device).manual_seed(seed + i)
        image = pipe(
            prompt=prompt,
            negative_prompt=cfg.inference.negative,
            num_inference_steps=cfg.eval.preview_steps,
            guidance_scale=cfg.inference.guidance,
            width=cfg.eval.preview_size,
            height=cfg.eval.preview_size,
            generator=gen,
        ).images[0]
        path = out_dir / f"preview-{i}.png"
        image.save(path)
        made.append(path)
    del pipe
    if torch.cuda.is_available():
        torch.cuda.empty_cache()
    return made


def evaluate_checkpoint(cfg: Config, store: Store, run_id: int, step: int, lora: Path,
                        val_loss: float | None, with_clip: bool = False) -> dict[str, Any]:
    clip = None
    if with_clip:
        try:
            made = previews(cfg, lora, cfg.ckpt_dir / f"previews-{step:07d}")
            clip = clip_score(made, cfg.eval.preview_prompts)
        except Exception as exc:  # a failed preview must not lose the checkpoint
            store.event("warn", "evaluate", f"clip scoring failed: {exc}")
    record(cfg, store, run_id, step, str(lora), val_loss, clip)
    best = promote_best(cfg, store)
    return {"step": step, "val_loss": val_loss, "clip": clip, "best": best}
