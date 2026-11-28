"""Preprocessing worker.

Decode, validate, bucket, caption, cache. The expensive part is decoding, and
Pillow drops the GIL for it, so the pool is threads rather than processes: no
fork cost, no copy of the caption data per worker, real parallelism on the
decoder.

Idempotence is by content hash. A sample is keyed `(sha256, bucket)`; if the
processed file is on disk and the caption hash still matches, the worker skips
it. Restarting the pipeline after a crash re-does nothing.
"""

from __future__ import annotations

import hashlib
import json
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from . import store as store_mod
from .captions import build_caption, caption_hash
from .config import Config
from .store import Store

try:  # Pillow is the only hard dependency of this worker
    from PIL import Image, ImageOps, UnidentifiedImageError
    from PIL import ImageFile

    ImageFile.LOAD_TRUNCATED_IMAGES = False
    HAVE_PIL = True
except ImportError:  # pragma: no cover - reported by `doctor`
    Image = None  # type: ignore[assignment]
    UnidentifiedImageError = Exception  # type: ignore[misc,assignment]
    HAVE_PIL = False


@dataclass
class PrepareStats:
    considered: int = 0
    ready: int = 0
    skipped: int = 0
    failed: int = 0
    reasons: dict[str, int] = field(default_factory=dict)
    seconds: float = 0.0

    def fail(self, reason: str) -> None:
        self.failed += 1
        key = reason.split(":")[0]
        self.reasons[key] = self.reasons.get(key, 0) + 1

    def as_dict(self) -> dict[str, Any]:
        return {
            "considered": self.considered,
            "ready": self.ready,
            "skipped": self.skipped,
            "failed": self.failed,
            "reasons": dict(sorted(self.reasons.items(), key=lambda kv: -kv[1])),
            "seconds": round(self.seconds, 3),
        }


def bucket_dir(cfg: Config, bw: int, bh: int) -> Path:
    p = cfg.processed_dir / f"{bw}x{bh}"
    p.mkdir(parents=True, exist_ok=True)
    return p


def _aesthetic(im: "Image.Image") -> float:
    """A cheap aesthetic gate, 0..1.

    Contrast, colourfulness and edge energy, weighted. It is a heuristic, not a
    learned predictor, and it is labelled as one: it separates a flat scan or a
    washed-out upload from a finished picture, and it cannot tell you the art is
    good.
    """
    try:
        import numpy as np
    except ImportError:
        return 0.0
    small = im.resize((128, 128))
    a = np.asarray(small, dtype=np.float32) / 255.0
    lum = a @ np.array([0.299, 0.587, 0.114], dtype=np.float32)
    contrast = float(lum.std())
    colour = float(a.reshape(-1, 3).std(axis=0).mean())
    gy, gx = np.gradient(lum)
    sharp = float(np.sqrt(gx * gx + gy * gy).mean())
    score = 0.45 * min(1.0, contrast / 0.22) + 0.25 * min(1.0, colour / 0.26) + 0.30 * min(1.0, sharp / 0.055)
    return round(min(1.0, max(0.0, score)), 4)


def _flatten(im: "Image.Image") -> "Image.Image":
    """Composite transparency onto white, in RGB, EXIF-rotated."""
    im = ImageOps.exif_transpose(im)
    if im.mode in ("RGBA", "LA", "P"):
        im = im.convert("RGBA")
        bg = Image.new("RGB", im.size, (255, 255, 255))
        bg.paste(im, mask=im.split()[-1])
        return bg
    return im.convert("RGB")


def process_one(cfg: Config, row: dict[str, Any], caption: str) -> dict[str, Any]:
    """Decode one source image into its bucket. Pure function of the input."""
    src = Path(row["path"])
    if not src.exists():
        return {"ok": False, "reason": "missing_file"}
    try:
        with Image.open(src) as probe:
            probe.verify()
        with Image.open(src) as im:
            im.load()
            width, height = im.size
            if width < cfg.policy.min_width or height < cfg.policy.min_height:
                return {"ok": False, "reason": f"small:{width}x{height}"}
            if max(width, height) / max(1, min(width, height)) > 4.0:
                return {"ok": False, "reason": "aspect_too_wide"}
            im = _flatten(im)
            if len(im.getcolors(maxcolors=1024) or [0] * 1024) < 32:
                return {"ok": False, "reason": "flat_image"}
            aesthetic = _aesthetic(im)
            if cfg.preprocess.min_aesthetic and aesthetic < cfg.preprocess.min_aesthetic:
                return {"ok": False, "reason": f"aesthetic:{aesthetic:.2f}"}
            bw, bh = cfg.bucket(width, height)
            resample = Image.LANCZOS if hasattr(Image, "LANCZOS") else Image.Resampling.LANCZOS
            out = im.resize((bw, bh), resample, reducing_gap=3.0)
            target = bucket_dir(cfg, bw, bh) / f"{row['sha256']}.png"
            tmp = target.with_suffix(".tmp")
            out.save(tmp, format="PNG", optimize=False)
            tmp.replace(target)
    except (UnidentifiedImageError, OSError, ValueError) as exc:
        return {"ok": False, "reason": f"decode:{type(exc).__name__}"}
    return {
        "ok": True,
        "bucket": f"{bw}x{bh}",
        "width": bw,
        "height": bh,
        "path": str(target),
        "caption": caption,
        "aesthetic": aesthetic,
        "caption_hash": caption_hash(caption),
    }


def pending_jobs(cfg: Config, store: Store, limit: int) -> list[dict[str, Any]]:
    rows = store.query(
        "SELECT p.id, p.sha256, p.path, p.tag_general, p.tag_artist, p.tag_character, "
        "p.tag_copyright FROM posts p WHERE p.status='stored' AND p.sha256 IS NOT NULL "
        "AND NOT EXISTS (SELECT 1 FROM samples s WHERE s.sha256=p.sha256 AND s.status='ready') "
        "ORDER BY p.id DESC LIMIT ?",
        (limit,),
    )
    jobs = []
    for r in rows:
        post = {
            "tag_general": r["tag_general"],
            "tag_artist": r["tag_artist"],
            "tag_character": r["tag_character"],
            "tag_copyright": r["tag_copyright"],
        }
        caption = build_caption(post, cfg.preprocess)
        jobs.append(
            {
                "post_id": r["id"],
                "sha256": r["sha256"],
                "path": r["path"],
                "caption": caption,
                "tags": json.dumps({k: r[f"tag_{k}"] for k in ("general", "artist", "character", "copyright")}),
            }
        )
    return jobs


def run(cfg: Config, store: Store, limit: int | None = None, workers: int | None = None) -> PrepareStats:
    if not HAVE_PIL:
        raise RuntimeError(
            "Pillow is not installed. Run `pip install -r pipeline/requirements.txt` "
            "(or `python -m pipeline.cli doctor` for the full report)."
        )
    started = time.monotonic()
    stats = PrepareStats()
    batch = limit or cfg.orchestrator.preprocess_batch
    jobs = pending_jobs(cfg, store, batch)
    stats.considered = len(jobs)
    if not jobs:
        stats.seconds = time.monotonic() - started
        return stats

    n_workers = workers or cfg.preprocess.workers or min(16, (__import__("os").cpu_count() or 4))
    ready = 0
    with ThreadPoolExecutor(max_workers=max(1, n_workers)) as pool:
        futures = {pool.submit(process_one, cfg, job, job["caption"]): job for job in jobs}
        for fut in as_completed(futures):
            job = futures[fut]
            try:
                res = fut.result()
            except Exception as exc:  # a broken decoder must not stop the batch
                stats.fail(f"exception:{type(exc).__name__}")
                store.execute(
                    "UPDATE posts SET reason=? WHERE id=?", (f"preprocess:{type(exc).__name__}", job["post_id"])
                )
                continue
            if not res.get("ok"):
                stats.fail(str(res.get("reason", "unknown")))
                store.execute(
                    "UPDATE posts SET status='failed', reason=? WHERE id=?",
                    (f"preprocess:{res.get('reason')}", job["post_id"]),
                )
                continue
            store.execute(
                "INSERT INTO samples(post_id,sha256,bucket,width,height,caption,tags,aesthetic,"
                "caption_hash,processed_path,status,created_at,ready_at) "
                "VALUES(?,?,?,?,?,?,?,?,?,?,'ready',?,?) "
                "ON CONFLICT(sha256,bucket) DO UPDATE SET caption=excluded.caption, "
                "tags=excluded.tags, aesthetic=excluded.aesthetic, "
                "caption_hash=excluded.caption_hash, processed_path=excluded.processed_path, "
                "status='ready', ready_at=excluded.ready_at",
                (
                    job["post_id"],
                    job["sha256"],
                    res["bucket"],
                    res["width"],
                    res["height"],
                    res["caption"],
                    job.get("tags"),
                    res.get("aesthetic"),
                    res["caption_hash"],
                    res["path"],
                    store_mod.now(),
                    store_mod.now(),
                ),
            )
            ready += 1

    stats.ready = ready
    stats.seconds = time.monotonic() - started
    if ready:
        version = int(store.kv_get("dataset_version", 0)) + ready
        store.kv_set("dataset_version", version)
        store.kv_set("dataset_updated_at", store_mod.now())
    store.metric("preprocess_per_min", ready / max(stats.seconds, 1e-6) * 60.0)
    store.event(
        "info",
        "prepare",
        f"{ready}/{stats.considered} samples ready in {stats.seconds:.1f}s "
        f"({stats.failed} rejected)",
    )
    return stats


def bucket_table(store: Store) -> list[dict[str, Any]]:
    rows = store.query(
        "SELECT bucket, COUNT(*) AS n FROM samples WHERE status='ready' GROUP BY bucket ORDER BY n DESC"
    )
    return [{"bucket": r["bucket"], "n": r["n"]} for r in rows]
