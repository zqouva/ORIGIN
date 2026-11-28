"""One config object, read from a JSON file that is *not* committed to git.

Secrets are never part of this file. The only credential the pipeline reads is
`DANBOORU_LOGIN` / `DANBOORU_API_KEY` from the environment, injected by the
host (Freebuff: Settings -> Project settings -> Secrets).
"""

from __future__ import annotations

import json
import os
from dataclasses import dataclass, field, fields
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CONFIG = ROOT / "pipeline" / "pipeline.json"


def _env_int(name: str, fallback: int) -> int:
    try:
        return int(os.environ.get(name, "") or fallback)
    except ValueError:
        return fallback


@dataclass
class DanbooruConfig:
    base_url: str = "https://danbooru.donmai.us"
    # Global read limit is 10 rps; the site asks long sessions to stay near 1.
    requests_per_second: float = 1.0
    burst: int = 3
    page_limit: int = 200  # API maximum
    timeout: float = 30.0
    max_retries: int = 5
    # Search tags applied to every enumeration pass. Empty = whole site.
    tags: str = "order:id"
    # Metadata only: never ask for fields the pipeline does not store.
    fields: str = ",".join(
        [
            "id",
            "created_at",
            "updated_at",
            "md5",
            "rating",
            "score",
            "source",
            "file_ext",
            "file_size",
            "image_width",
            "image_height",
            "tag_string_general",
            "tag_string_artist",
            "tag_string_character",
            "tag_string_copyright",
            "tag_string_meta",
            "tag_count",
            "is_deleted",
            "is_banned",
            "is_flagged",
            "is_pending",
            "file_url",
        ]
    )


@dataclass
class PolicyConfig:
    """What may be downloaded and trained on.

    Two modes, both recorded per file in the manifest:

    * `open` (default) — the operator has decided the intended use is
      acceptable. Every post that passes the safety and quality filters below is
      acquired; its manifest row says `operator-declared`, which is what it is.
      Danbooru's terms grant the site hosting rights and put use of the content
      on the user, so this is a risk the operator takes, not a permission the
      site hands out — the manifest records the decision rather than inventing a
      licence.
    * `granted` — only posts covered by an explicit grant in `licenses.json`.
      Use this when the corpus has to be auditable to a third party.

    Metadata is recorded for every post in both modes.
    """

    mode: str = "open"  # open | granted
    declared_license: str = "operator-declared"
    declared_evidence: str = "policy.mode=open: operator accepts responsibility for intended use"
    # Optional quality floor on the community score.
    min_score: int = 0
    licenses_file: str = "pipeline/licenses.json"
    # Danbooru's `g` (general) and `s` (sensitive: swimwear, mild ecchi). Both
    # are long form here; the source codes are normalised on entry.
    allowed_ratings: list[str] = field(default_factory=lambda: ["general", "sensitive"])
    # Explicit and questionable content is never acquired.
    blocked_ratings: list[str] = field(default_factory=lambda: ["explicit", "questionable"])
    # Hard tag blocklist: anything that makes a sample unsafe or useless.
    excluded_tags: list[str] = field(
        default_factory=lambda: [
            "loli",
            "shota",
            "child",
            "toddler",
            "real_person",
            "photo",
            "cosplay",
            "ai-generated",
            "text",
            "english_text",
            "watermark",
            "sample_watermark",
            "bad_id",
            "bad_pixiv_id",
            "bad_twitter_id",
            "third-party_edit",
            "animated",
            "video",
            "ugoira",
        ]
    )
    min_width: int = 512
    min_height: int = 512
    allowed_ext: list[str] = field(default_factory=lambda: ["jpg", "jpeg", "png", "webp"])
    max_file_mb: float = 24.0


@dataclass
class HFConfig:
    """Hub dataset shards. `prefix` picks the image grid to pull from."""

    repo: str = "nyanko7/danbooru2023"
    revision: str = "main"
    prefix: str = "recent/"
    # glob for the webdataset backend, relative to the repo root
    pattern: str = "**/*.tar"
    token_env: str = "HF_TOKEN"
    metadata_path: str = "metadata/posts.json"
    timeout: float = 120.0
    keep_shards: bool = False


@dataclass
class PreprocessConfig:
    # Buckets are the training grid. Aspect ratio is preserved by choosing the
    # bucket whose shape is closest and whose area does not exceed the target.
    max_pixels: int = 1024 * 1024
    min_side: int = 512
    workers: int = 0  # 0 = cpu_count
    output_format: str = "png"
    # SDXL's bucket grid: no bucket is wider or taller than this, whatever the
    # area allows, because the UNet's attention cost grows with the long side.
    max_side: int = 1024
    # A caption longer than this is truncated at a tag boundary.
    max_caption_tags: int = 48
    trigger: str = "origin_style"
    quality_prefix: str = "masterpiece, best quality"
    # Cheap aesthetic gate on the decoded image: contrast, colourfulness,
    # sharpness and noise. 0 disables it. This is a heuristic, not a predictor.
    min_aesthetic: float = 0.0
    drop_tags: list[str] = field(
        default_factory=lambda: [
            "highres",
            "absurdres",
            "incredibly_absurdres",
            "commentary",
            "commentary_request",
            "translation_request",
            "translated",
            "english_commentary",
            "artist_name",
            "web_address",
            "character_request",
            "bad_source",
        ]
    )


@dataclass
class DitConfig:
    """The transformer backbone, trained from scratch on the dataset's latents.

    No base checkpoint and no LoRA: this is a diffusion transformer (patchified
    latents, adaLN-Zero, cross-attention to the caption tokens) learning the
    dataset directly. Small enough to train on one GPU, which is the point — it
    makes the training auditable end to end.
    """

    latent_size: int = 32          # SD VAE latents are 1/8 of the image
    patch_size: int = 2
    dim: int = 384
    depth: int = 6
    heads: int = 6
    in_channels: int = 4
    text_dim: int = 768            # CLIP-L hidden size
    text_model: str = "openai/clip-vit-large-patch14"
    dropout: float = 0.0
    ema_decay: float = 0.9995
    # Min-SNR-γ loss weighting (Hang et al., 2023): down-weights the trivial
    # high-noise and low-noise ends so one batch's gradient is dominated by the
    # timesteps that actually teach structure.
    min_snr_gamma: float = 5.0
    sample_steps: int = 50
    sample_every: int = 2000
    # Checkpoints are ~90 MB each; keep the newest few and the resume target.
    keep_checkpoints: int = 3


@dataclass
class TrainConfig:
    # `lora` fine-tunes a pretrained U-Net; `dit` trains the transformer above.
    backend: str = "lora"  # lora | dit
    base_model: str = "stabilityai/stable-diffusion-xl-base-1.0"
    # LoRA
    rank: int = 16
    alpha: int = 16.0
    dropout: float = 0.0
    # Optimisation
    batch_size: int = 4
    grad_accum: int = 4
    lr: float = 1e-4
    weight_decay: float = 0.01
    warmup: int = 100
    max_steps: int = 20000
    # A "chunk" is how many steps one unattended cycle runs before evaluation.
    steps_per_chunk: int = 500
    save_every: int = 250
    mixed_precision: str = "bf16"  # bf16 | fp16 | no
    gradient_checkpointing: bool = True
    latent_cache: bool = True
    num_workers: int = 4
    prefetch: int = 4
    # Enough new samples to justify another chunk of training.
    min_new_samples: int = 200
    seed: int = 0
    # --- quality recipe (the part of a V3-class model's training that is
    # public): tag dropout so one prompt can be sampled at several guidance
    # strengths, quality tags in every caption, aspect buckets, EMA weights.
    tag_dropout: float = 0.1
    quality_dataset: bool = True   # require score >= policy.min_score and aesthetic pass
    min_snr_gamma: float = 5.0
    # Run the DiT against random latents and a stub text encoder: same code,
    # no diffusers, no weights, no GPU. For exercising the trainer, not art.
    smoke: bool = False


@dataclass
class EvalConfig:
    every_steps: int = 500
    val_fraction: float = 0.1
    val_batches: int = 8
    preview_prompts: list[str] = field(
        default_factory=lambda: [
            "origin_style, 1girl, solo, portrait, upper body, looking at viewer, soft light",
            "origin_style, scenery, city, night, rain, streetlight, cinematic",
        ]
    )
    preview_steps: int = 24
    preview_size: int = 768
    # Keep the checkpoint with the lowest validation loss unless CLIP is
    # available, in which case the higher mean image-text score wins.
    metric: str = "auto"


@dataclass
class OrchestratorConfig:
    poll_seconds: float = 30.0
    acquire_batch_pages: int = 4
    acquire_min_interval: float = 120.0
    preprocess_batch: int = 512
    stop_after_cycles: int = 0  # 0 = run forever


@dataclass
class InferenceConfig:
    host: str = "0.0.0.0"
    port: int = 3010
    steps: int = 28
    guidance: float = 5.5
    negative: str = "lowres, bad anatomy, bad hands, extra digits, watermark, signature, jpeg artifacts, blurry"
    max_concurrent: int = 1


@dataclass
class Config:
    data_dir: str = "pipeline-data"
    danbooru: DanbooruConfig = field(default_factory=DanbooruConfig)
    policy: PolicyConfig = field(default_factory=PolicyConfig)
    preprocess: PreprocessConfig = field(default_factory=PreprocessConfig)
    train: TrainConfig = field(default_factory=TrainConfig)
    eval: EvalConfig = field(default_factory=EvalConfig)
    orchestrator: OrchestratorConfig = field(default_factory=OrchestratorConfig)
    inference: InferenceConfig = field(default_factory=InferenceConfig)
    dit: DitConfig = field(default_factory=DitConfig)
    hf: HFConfig = field(default_factory=HFConfig)

    # ---------------------------------------------------------------- paths --
    @property
    def root(self) -> Path:
        p = Path(self.data_dir)
        return p if p.is_absolute() else (ROOT / p)

    @property
    def db_path(self) -> Path:
        return self.root / "pipeline.db"

    @property
    def raw_dir(self) -> Path:
        return self.root / "raw"

    @property
    def processed_dir(self) -> Path:
        return self.root / "processed"

    @property
    def cache_dir(self) -> Path:
        return self.root / "cache"

    @property
    def ckpt_dir(self) -> Path:
        return self.root / "checkpoints"

    @property
    def licenses_path(self) -> Path:
        p = Path(self.policy.licenses_file)
        return p if p.is_absolute() else (ROOT / p)

    def ensure_dirs(self) -> None:
        for p in (self.root, self.raw_dir, self.processed_dir, self.cache_dir, self.ckpt_dir):
            p.mkdir(parents=True, exist_ok=True)
        (self.cache_dir / "latents").mkdir(parents=True, exist_ok=True)

    def bucket(self, width: int, height: int) -> tuple[int, int]:
        """Nearest training bucket that keeps the aspect ratio and the area."""
        target = self.preprocess.max_pixels
        best: tuple[float, int, int] | None = None
        step = 64
        cap = self.preprocess.max_side
        for w in range(step, cap + step, step):
            h = int(round(w * height / max(1, width) / step) * step)
            if h < step or h > cap:
                continue
            if w * h > target:
                break
            # Prefer the largest area that fits; break ties by aspect error.
            aspect_err = abs((w / h) - (width / max(1, height)))
            score = (w * h) - aspect_err * target * 0.25
            if best is None or score > best[0]:
                best = (score, w, h)
        if best is None:
            return (512, 512)
        return (best[1], best[2])

    # ---------------------------------------------------------------- io ----
    def to_dict(self) -> dict[str, Any]:
        return _asdict(self)


def _asdict(obj: Any) -> Any:
    if hasattr(obj, "__dataclass_fields__"):
        return {f.name: _asdict(getattr(obj, f.name)) for f in fields(obj)}
    if isinstance(obj, list):
        return [_asdict(v) for v in obj]
    return obj


def _merge(target: Any, data: dict[str, Any]) -> None:
    for f in fields(target):
        if f.name not in data:
            continue
        value = data[f.name]
        current = getattr(target, f.name)
        if hasattr(current, "__dataclass_fields__") and isinstance(value, dict):
            _merge(current, value)
        else:
            setattr(target, f.name, value)


def load(path: str | os.PathLike[str] | None = None) -> Config:
    cfg = Config()
    candidate = Path(path) if path else Path(os.environ.get("ORIGIN_PIPELINE_CONFIG", DEFAULT_CONFIG))
    if candidate.exists():
        data = json.loads(candidate.read_text())
        _merge(cfg, data)
    cfg.data_dir = os.environ.get("ORIGIN_PIPELINE_DATA", cfg.data_dir)
    cfg.danbooru.requests_per_second = float(
        os.environ.get("ORIGIN_RPS", cfg.danbooru.requests_per_second)
    )
    cfg.inference.port = _env_int("ORIGIN_INFERENCE_PORT", cfg.inference.port)
    return cfg
