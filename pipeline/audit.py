"""Audit: what is actually in the dataset, and what each backbone costs.

Two questions, because they fail differently:

* **Dataset** — duplicate rate, rating mix, bucket balance, caption lengths, tag
  coverage, how many tags appear once (a long tail of singletons trains a model
  to memorise, not to generalise), and whether every kept file still has its
  licence row.
* **Training** — parameters, FLOPs per sample, steps per epoch and an estimated
  VRAM floor for each backend, computed from the config rather than measured, so
  a training run can be sized before it is started.

Nothing here needs a GPU, and nothing here is a benchmark: it is arithmetic over
the rows the pipeline already wrote.
"""

from __future__ import annotations

import json
from collections import Counter
from pathlib import Path
from typing import Any

from .config import Config
from .dit import model_plan
from .store import Store

LORA_BASE_PARAMS = {"xl": 2_567_000_000, "sd15": 860_000_000}


def dataset_audit(store: Store, cfg: Config) -> dict[str, Any]:
    posts_total = store.scalar("SELECT COUNT(*) FROM posts")
    stored = store.scalar("SELECT COUNT(*) FROM posts WHERE status='stored'")
    samples = store.scalar("SELECT COUNT(*) FROM samples WHERE status='ready'")
    files = store.scalar("SELECT COUNT(*) FROM files")
    manifest = store.scalar("SELECT COUNT(*) FROM manifest")
    msamples = store.scalar("SELECT COUNT(*) FROM samples WHERE status='ready' AND sha256 NOT IN (SELECT sha256 FROM manifest)")

    ratings = {
        r["rating"] or "unknown": r["n"]
        for r in store.query(
            "SELECT rating, COUNT(*) AS n FROM posts WHERE status='stored' GROUP BY rating"
        )
    }
    exclusions = {
        (r["reason"] or "unknown"): r["n"]
        for r in store.query(
            "SELECT reason, COUNT(*) AS n FROM posts WHERE status='excluded' GROUP BY reason ORDER BY n DESC LIMIT 10"
        )
    }
    buckets = {
        r["bucket"]: r["n"]
        for r in store.query(
            "SELECT bucket, COUNT(*) AS n FROM samples WHERE status='ready' GROUP BY bucket ORDER BY n DESC"
        )
    }
    row = store.one(
        "SELECT AVG(aesthetic) a, MIN(aesthetic) mn, MAX(aesthetic) mx, "
        "AVG(LENGTH(caption)) cl, MAX(LENGTH(caption)) cmax, "
        "AVG(LENGTH(tags)) tz, COUNT(*) n FROM samples WHERE status='ready'"
    )
    stats = dict(row) if row is not None else {}

    tag_counter: Counter[str] = Counter()
    for row in store.query(
        "SELECT p.tag_general FROM samples s JOIN posts p ON p.id = s.post_id "
        "WHERE s.status='ready' AND p.tag_general IS NOT NULL"
    ):
        for tag in str(row["tag_general"] or "").split():
            tag_counter[tag] += 1
    total_tag_instances = sum(tag_counter.values())
    singletons = sum(1 for n in tag_counter.values() if n == 1)
    top = tag_counter.most_common(15)

    licences = {
        (r["license"] or "unknown"): r["n"]
        for r in store.query("SELECT license, COUNT(*) AS n FROM manifest GROUP BY license ORDER BY n DESC")
    }
    sources = {
        (r["source"] or "unknown"): r["n"]
        for r in store.query("SELECT source, COUNT(*) AS n FROM posts WHERE status='stored' GROUP BY source ORDER BY n DESC")
    }
    dup_posts = store.scalar("SELECT COUNT(*) FROM (SELECT sha256 FROM posts WHERE sha256 IS NOT NULL GROUP BY sha256 HAVING COUNT(*)>1)")

    return {
        "posts_indexed": posts_total,
        "posts_stored": stored,
        "samples_ready": samples,
        "files": files,
        "duplicate_hashes": dup_posts,
        "manifest_rows": manifest,
        "samples_without_manifest": msamples,
        "ratings": ratings,
        "exclusions": exclusions,
        "buckets": buckets,
        "dimensions_buckets": len(buckets),
        "aesthetic": {
            "mean": round(stats.get("a") or 0, 3),
            "min": round(stats.get("mn") or 0, 3),
            "max": round(stats.get("mx") or 0, 3),
        },
        "caption_chars": {
            "mean": round(stats.get("cl") or 0, 1),
            "max": int(stats.get("cmax") or 0),
        },
        "tags": {
            "unique": len(tag_counter),
            "instances": total_tag_instances,
            "singleton_tags": singletons,
            "singleton_fraction": round(singletons / max(1, len(tag_counter)), 3),
            "mean_per_sample": round(total_tag_instances / max(1, samples), 1),
            "top": top,
        },
        "licences": licences,
        "sources": sources,
    }


def training_audit(cfg: Config, store: Store) -> dict[str, Any]:
    ready = store.scalar("SELECT COUNT(*) FROM samples WHERE status='ready'")
    eff = max(1, cfg.train.batch_size * cfg.train.grad_accum)
    steps_per_epoch = max(1, ready // eff)
    dit = model_plan(cfg)
    is_xl = "xl" in cfg.train.base_model.lower()
    base = LORA_BASE_PARAMS["xl" if is_xl else "sd15"]
    unet_share = 0.62  # the U-Net is roughly this much of an SDXL model
    # FLOPs are only comparable per output pixel: the LoRA generates at
    # `max_side`, the DiT at latent_size*8. Reporting a raw ratio between them
    # would be comparing two different pictures.
    lora_px = cfg.preprocess.max_side * cfg.preprocess.max_side
    dit_px = (cfg.dit.latent_size * 8) ** 2
    tokens = (cfg.preprocess.max_side // 16) ** 2  # area proxy for a convnet
    lora_flops = 6 * base * unet_share * tokens / 1e9
    return {
        "samples": ready,
        "effective_batch": eff,
        "steps_per_epoch": steps_per_epoch,
        "planned_steps": min(cfg.train.max_steps, max(cfg.train.steps_per_chunk, steps_per_epoch * 10)),
        "lora": {
            "base_model": cfg.train.base_model,
            "base_params_m": round(base / 1e6),
            "unet_params_m": round(base * unet_share / 1e6),
            "trainable_params_m": None,
            "trainable_params_note": (
                f"rank {cfg.train.rank} on this base lands around "
                f"{max(1, round(1.2 * cfg.train.rank))}-{max(2, round(3.0 * cfg.train.rank))}M; "
                "the exact count needs torch and the weights loaded"
            ),
            "resolution_px": lora_px,
            "gflops_per_sample": round(lora_flops, 1),
            "gflops_per_megapixel": round(lora_flops / (lora_px / 1e6), 1),
            "vram_estimate_gb": round(base * unet_share * 2 / 1e9 + 6.5, 1),
            "note": "approximate: a convnet does not scale as tokens, so this is an area proxy",
        },
        "dit": {
            "params_m": dit["params_m"],
            "tokens": dit["tokens"],
            "resolution_px": dit_px,
            "gflops_per_sample": dit["gflops_per_sample"],
            "gflops_per_megapixel": round(dit["gflops_per_sample"] / max(1e-6, dit_px / 1e6), 1),
            "vram_estimate_gb": dit["vram_estimate_gb"],
            "trainable_params_m": dit["params_m"],
            "note": "every parameter is trained here; no frozen base model",
        },
        "compare": {
            "dit_vs_lora_vram_ratio": round(
                dit["vram_estimate_gb"] / max(0.1, base * unet_share * 2 / 1e9 + 6.5), 2
            ),
            # per megapixel of output, which is the only fair way to compare them
            "dit_vs_lora_flops_per_mp_ratio": round(
                (dit["gflops_per_sample"] / (dit_px / 1e6))
                / max(0.1, lora_flops / (lora_px / 1e6)),
                3,
            ),
            "note": "the DiT trains at 256px, the LoRA generates at max_side: compare per megapixel",
        },
        "approximate": True,
    }


def render(report: dict[str, Any]) -> str:
    d = report["dataset"]
    t = report["training"]
    lines = [
        "DATASET",
        f"  indexed {d['posts_indexed']:,} · stored {d['posts_stored']:,} · samples {d['samples_ready']:,}"
        f" · files {d['files']:,} · duplicate hashes {d['duplicate_hashes']}",
        f"  manifest {d['manifest_rows']:,} rows · samples missing a manifest row {d['samples_without_manifest']}",
        f"  ratings {d['ratings']}",
        f"  top exclusions {d['exclusions']}",
        f"  buckets {d['buckets']}",
        f"  aesthetic mean {d['aesthetic']['mean']} (min {d['aesthetic']['min']}, max {d['aesthetic']['max']})",
        f"  caption chars mean {d['caption_chars']['mean']} (max {d['caption_chars']['max']})",
        f"  tags: {d['tags']['unique']:,} unique · {d['tags']['mean_per_sample']} per sample"
        f" · singletons {d['tags']['singleton_fraction']:.0%}",
        f"  licences {d['licences']}",
        "",
        "TRAINING (estimated)",
        f"  samples {t['samples']:,} · effective batch {t['effective_batch']} · "
        f"{t['steps_per_epoch']} steps/epoch · planned {t['planned_steps']:,}",
        f"  LoRA  {t['lora']['base_model']}: {t['lora']['unet_params_m']}M U-Net, "
        f"{t['lora']['gflops_per_sample']} GFLOP/sample at {t['lora']['resolution_px'] ** 0.5:.0f}px "
        f"({t['lora']['gflops_per_megapixel']} GFLOP/MP), ~{t['lora']['vram_estimate_gb']} GB",
        f"  DiT   {t['dit']['params_m']}M params ({t['dit']['tokens']} tokens), fully trained: "
        f"{t['dit']['gflops_per_sample']} GFLOP/sample at {t['dit']['resolution_px'] ** 0.5:.0f}px "
        f"({t['dit']['gflops_per_megapixel']} GFLOP/MP), ~{t['dit']['vram_estimate_gb']} GB",
        f"  DiT/LoRA: {t['compare']['dit_vs_lora_vram_ratio']}× VRAM, "
        f"{t['compare']['dit_vs_lora_flops_per_mp_ratio']}× FLOPs per output megapixel",
    ]
    if d["tags"]["top"]:
        lines.append("  top tags: " + ", ".join(f"{tag}×{n}" for tag, n in d["tags"]["top"]))
    return "\n".join(lines)


def run(cfg: Config, store: Store, json_out: str | None = None) -> dict[str, Any]:
    report = {
        "dataset": dataset_audit(store, cfg),
        "training": training_audit(cfg, store),
        "config": {
            "backend": cfg.train.backend,
            "base_model": cfg.train.base_model,
            "buckets_max_side": cfg.preprocess.max_side,
            "policy_mode": cfg.policy.mode,
        },
    }
    if json_out:
        path = Path(json_out)
        path.write_text(json.dumps(report, indent=2) + "\n")
        report["written"] = str(path)
    return report
