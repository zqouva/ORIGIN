"""Command line for the pipeline.

    python -m pipeline.cli doctor
    python -m pipeline.cli init
    python -m pipeline.cli acquire --pages 4
    python -m pipeline.cli import-local --path fixtures --license test-fixture
    python -m pipeline.cli prepare --limit 64
    python -m pipeline.cli plan
    python -m pipeline.cli train --steps 200
    python -m pipeline.cli dashboard
    python -m pipeline.cli serve
    python -m pipeline.cli loop --cycles 3
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import sys
from pathlib import Path
from typing import Any

from . import __version__
from . import acquire as acquire_mod
from . import evaluate as evaluate_mod
from . import preprocess as preprocess_mod
from . import trainer as trainer_mod
from .config import ROOT, Config, load
from .danbooru import DanbooruClient, DanbooruError
from .local_source import import_tree
from . import policy as policy_mod
from . import store as store_mod
from .policy import LicensePolicy, write_default
from .store import Store


def _store(cfg: Config) -> Store:
    cfg.ensure_dirs()
    return Store(cfg.db_path)


def _policy(cfg: Config) -> LicensePolicy:
    write_default(cfg.licenses_path)
    return LicensePolicy(cfg.policy, cfg.licenses_path)


def _print(obj: Any) -> None:
    print(json.dumps(obj, indent=2, default=str))


# ------------------------------------------------------------------- doctor --
def cmd_doctor(cfg: Config, args: argparse.Namespace) -> int:
    report: dict[str, Any] = {
        "pipeline": __version__,
        "python": sys.version.split()[0],
        "cwd": str(Path.cwd()),
        "data_dir": str(cfg.root),
    }
    libs = {}
    for name in ("PIL", "numpy", "torch", "diffusers", "transformers", "peft", "safetensors"):
        try:
            module = __import__(name)
            libs[name] = getattr(module, "__version__", "present")
        except ImportError:
            libs[name] = None
    report["libraries"] = libs
    if libs.get("torch"):
        import torch

        report["cuda"] = {
            "available": torch.cuda.is_available(),
            "devices": torch.cuda.device_count(),
            "name": torch.cuda.get_device_name(0) if torch.cuda.is_available() else None,
        }
    else:
        report["cuda"] = {"available": False, "reason": "torch not installed"}
    policy = _policy(cfg)
    report["licensing"] = {
        "file": str(cfg.licenses_path),
        "grants": len(policy.grants),
        "error": policy.error,
        "default": "deny",
    }
    report["credentials"] = {
        "DANBOORU_LOGIN": bool(os.environ.get("DANBOORU_LOGIN")),
        "DANBOORU_API_KEY": bool(os.environ.get("DANBOORU_API_KEY")),
        "note": "both are needed for authenticated reads; neither is ever written to disk",
    }
    if cfg.db_path.exists():
        report["database"] = Store(cfg.db_path).counts()
    if args.network:
        try:
            report["danbooru"] = DanbooruClient(cfg.danbooru).probe()
        except DanbooruError as exc:
            report["danbooru"] = {"ok": False, "error": str(exc)}
    _print(report)
    return 0


def cmd_init(cfg: Config, args: argparse.Namespace) -> int:
    cfg.ensure_dirs()
    write_default(cfg.licenses_path)
    store = Store(cfg.db_path)
    store.event("info", "init", f"pipeline {__version__} initialised")
    cfg_file = ROOT / "pipeline" / "pipeline.json"
    if not cfg_file.exists():
        cfg_file.write_text(json.dumps(cfg.to_dict(), indent=2) + "\n")
    _print(
        {
            "data": str(cfg.root),
            "database": str(cfg.db_path),
            "licences": str(cfg.licenses_path),
            "config": str(cfg_file),
        }
    )
    return 0


# ------------------------------------------------------------------ acquire --
def cmd_acquire(cfg: Config, args: argparse.Namespace) -> int:
    store = _store(cfg)
    policy = _policy(cfg)
    client = DanbooruClient(cfg.danbooru)
    if args.reset_cursor:
        store.cursor_set("posts_before", None)
        store.cursor_set("posts_after", None)
    stats = acquire_mod.run(
        cfg, store, client, policy,
        max_pages=args.pages,
        mode=args.mode,
        tags=args.tags,
        download_workers=args.workers,
    )
    _print({**stats.as_dict(), **client.stats()})
    return 0


def cmd_hf(cfg: Config, args: argparse.Namespace) -> int:
    from .hf_source import ApiTags, DbTags, Hub, NoTags, ingest_metadata
    from . import hf_source

    store = _store(cfg)
    policy = _policy(cfg)
    if args.repo:
        cfg.hf.repo = args.repo
    if args.rev:
        cfg.hf.revision = args.rev
    if args.prefix:
        cfg.hf.prefix = args.prefix
    hub = Hub(cfg.hf)

    if args.list:
        try:
            shards = hub.list_shards()
        except hf_source.HubError as exc:
            print(str(exc), file=sys.stderr)
            return 2
        _print({
            "repo": hub.repo,
            "prefix": cfg.hf.prefix,
            "shards": len(shards),
            "bytes": sum(s.size for s in shards),
            "first": [s.path for s in shards[:5]],
            "token_present": bool(hub.token),
        })
        return 0

    if args.ingest_metadata:
        try:
            _print(ingest_metadata(cfg, store, hub, limit=args.limit))
        except hf_source.HubError as exc:
            print(str(exc), file=sys.stderr)
            return 2
        return 0

    if args.tags == "db":
        tags = DbTags(store)
    elif args.tags == "api":
        tags = ApiTags(DanbooruClient(cfg.danbooru))
    else:
        tags = NoTags()

    if args.backend == "wds":
        from . import wds_source

        if args.pattern:
            cfg.hf.pattern = args.pattern
        try:
            stats = wds_source.run(
                cfg, store, policy, tags,
                max_shards=args.shards,
                max_images=args.images,
                pattern=args.pattern,
            )
        except (wds_source.WdsError, hf_source.HubError) as exc:
            print(str(exc), file=sys.stderr)
            return 2
        _print({**stats.as_dict(), "repo": cfg.hf.repo, "pattern": cfg.hf.pattern,
                "authenticated": bool(wds_source.token())})
        return 0

    try:
        stats = hf_source.run(
            cfg, store, hub, policy, tags,
            max_shards=args.shards,
            max_images=args.images,
            keep_shards=True if args.keep_shards else None,
        )
    except hf_source.HubError as exc:
        print(str(exc), file=sys.stderr)
        return 2
    _print({**stats.as_dict(), **hub.stats()})
    return 0


def cmd_import_local(cfg: Config, args: argparse.Namespace) -> int:
    store = _store(cfg)
    _print(import_tree(cfg, store, Path(args.path).resolve(), args.license, args.evidence))
    return 0


def cmd_prepare(cfg: Config, args: argparse.Namespace) -> int:
    store = _store(cfg)
    stats = preprocess_mod.run(cfg, store, limit=args.limit, workers=args.workers)
    _print({**stats.as_dict(), "buckets": preprocess_mod.bucket_table(store)})
    return 0


def cmd_retag(cfg: Config, args: argparse.Namespace) -> int:
    """Fill in tags for stored posts that were ingested without them.

    A shard can be stored at 80 images/second only if nothing calls the API per
    image; this is the other half of that bargain, at the API's own 1 rps pace.
    Resumable: it only ever looks at posts whose `tag_general` is empty.
    """
    store = _store(cfg)
    client = DanbooruClient(cfg.danbooru)
    limit = int(args.limit or 0)
    rows = store.query(
        "SELECT id FROM posts WHERE status='stored' "
        "AND (tag_general IS NULL OR tag_general='') ORDER BY id "
        + ("LIMIT ?" if limit else ""),
        (limit,) if limit else (),
    )
    print(f"retagging {len(rows)} stored posts at {cfg.danbooru.requests_per_second}/s", flush=True)
    done = failed = 0
    for i, row in enumerate(rows, 1):
        pid = int(row["id"])
        try:
            data, _ = client.get_json(
                f"{cfg.danbooru.base_url.rstrip('/')}/posts/{pid}.json"
            )
        except Exception as exc:
            failed += 1
            if failed <= 5:
                print(f"  {pid}: {exc}", flush=True)
            continue
        store.execute(
            "UPDATE posts SET tag_general=?, tag_artist=?, tag_character=?, "
            "tag_copyright=?, tag_meta=?, tag_count=?, score=?, rating=?, updated_at=? "
            "WHERE id=?",
            (
                data.get("tag_string_general"), data.get("tag_string_artist"),
                data.get("tag_string_character"), data.get("tag_string_copyright"),
                data.get("tag_string_meta"), int(data.get("tag_count") or 0),
                int(data.get("score") or 0), policy_mod.normalize_rating(data.get("rating")),
                store_mod.now(), pid,
            ),
        )
        store.execute(
            "INSERT OR REPLACE INTO post_tags(id,rating,score,tag_general,tag_artist,"
            "tag_character,tag_copyright,tag_meta,fetched_at) VALUES(?,?,?,?,?,?,?,?,?)",
            (
                pid, policy_mod.normalize_rating(data.get("rating")), int(data.get("score") or 0),
                data.get("tag_string_general"), data.get("tag_string_artist"),
                data.get("tag_string_character"), data.get("tag_string_copyright"),
                data.get("tag_string_meta"), store_mod.now(),
            ),
        )
        done += 1
        if i % 25 == 0:
            print(f"  {i}/{len(rows)} tagged", flush=True)
    result = {"candidates": len(rows), "tagged": done, "failed": failed}
    _print(result)
    return 0


def cmd_plan(cfg: Config, args: argparse.Namespace) -> int:
    store = _store(cfg)
    plan = trainer_mod.build_plan(cfg, store)
    out = plan.as_dict()
    out["approximate"] = True
    out["note"] = "vram/disk are estimates from the config, not measurements"
    _print(out)
    return 0


def cmd_audit(cfg: Config, args: argparse.Namespace) -> int:
    from . import audit

    store = _store(cfg)
    report = audit.run(cfg, store, json_out=args.json)
    print(audit.render(report))
    if args.json:
        print(f"\nwritten to {args.json}")
    return 0


def cmd_train(cfg: Config, args: argparse.Namespace) -> int:
    store = _store(cfg)
    if args.backend:
        cfg.train.backend = args.backend
    if cfg.train.backend == "dit":
        from .dit import DiTTrainer

        if getattr(args, "smoke", False):
            cfg.train.smoke = True
        try:
            result = DiTTrainer(cfg, store).train_chunk(steps=args.steps or None)
        except trainer_mod.MissingDependency as exc:
            print(str(exc), file=sys.stderr)
            return 2
        _print(result)
        return 0

    trainer = trainer_mod.Trainer(cfg, store)
    try:
        result = trainer.train_chunk(steps=args.steps, evaluate=not args.no_eval)
    except trainer_mod.MissingDependency as exc:
        print(str(exc), file=sys.stderr)
        return 2
    row = store.one(
        "SELECT path FROM checkpoints WHERE run_id=? AND step=?", (result["run_id"], result["step"])
    )
    if row:
        result["evaluation"] = evaluate_mod.evaluate_checkpoint(
            cfg, store, result["run_id"], result["step"], Path(row["path"]),
            result.get("val_loss"), with_clip=args.clip,
        )
    _print(result)
    return 0


def cmd_eval(cfg: Config, args: argparse.Namespace) -> int:
    store = _store(cfg)
    best = store.one("SELECT * FROM checkpoints ORDER BY id DESC LIMIT 1")
    if not best:
        print("no checkpoints yet", file=sys.stderr)
        return 1
    _print(
        evaluate_mod.evaluate_checkpoint(
            cfg, store, best["run_id"], best["step"], Path(best["path"]),
            best["val_loss"], with_clip=args.clip,
        )
    )
    return 0


def cmd_dashboard(cfg: Config, args: argparse.Namespace) -> int:
    from .dashboard import Dashboard

    store = _store(cfg)
    Dashboard(cfg, store, args.host, args.port).serve()
    return 0


def cmd_serve(cfg: Config, args: argparse.Namespace) -> int:
    from .inference import serve

    cfg.inference.port = args.port or cfg.inference.port
    serve(cfg, _store(cfg))
    return 0


def cmd_loop(cfg: Config, args: argparse.Namespace) -> int:
    from .orchestrator import Orchestrator

    store = _store(cfg)
    policy = _policy(cfg)
    if args.smoke:
        cfg.train.smoke = True
    if args.backend:
        cfg.train.backend = args.backend
    if args.steps:
        cfg.train.steps_per_chunk = args.steps
    if args.min_new_samples is not None:
        cfg.train.min_new_samples = args.min_new_samples
    client = DanbooruClient(cfg.danbooru)
    Orchestrator(cfg, store, client, policy, source=args.source).run(cycles=args.cycles)
    return 0


def cmd_daemon(cfg: Config, args: argparse.Namespace) -> int:
    from .daemon import TrainingDaemon

    if args.backend:
        cfg.train.backend = args.backend
    if args.smoke:
        cfg.train.smoke = True
    store = _store(cfg)
    TrainingDaemon(cfg, store).run(
        cycles=args.cycles, chunk_steps=args.steps or None
    )
    return 0


def cmd_control(cfg: Config, args: argparse.Namespace) -> int:
    from .daemon import command_start, read_status

    _print(command_start(cfg, args.action))
    _print(read_status(cfg))
    return 0


def cmd_status(cfg: Config, args: argparse.Namespace) -> int:
    store = _store(cfg)
    _print(store.summary())
    return 0


def cmd_manifests(cfg: Config, args: argparse.Namespace) -> int:
    store = _store(cfg)
    rows = store.query("SELECT * FROM manifest ORDER BY stored_at DESC")
    out = Path(args.out) if args.out else cfg.root / "licensing-manifest.jsonl"
    with out.open("w") as fh:
        for row in rows:
            fh.write(json.dumps(dict(row)) + "\n")
    _print({"rows": len(rows), "path": str(out)})
    return 0


# -------------------------------------------------------------------- parser --
def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="pipeline", description="ORIGIN dataset + training pipeline")
    p.add_argument("--config", help="path to pipeline.json")
    p.add_argument("--data", help="override the data directory")
    sub = p.add_subparsers(dest="command", required=True)

    d = sub.add_parser("doctor", help="report libraries, GPU, credentials, database")
    d.add_argument("--network", action="store_true", help="also probe the API")
    d.set_defaults(func=cmd_doctor)

    d = sub.add_parser("init", help="create directories, config and grant file")
    d.set_defaults(func=cmd_init)

    hf = sub.add_parser("hf", help="acquire from a HuggingFace dataset shard repo")
    hf.add_argument("--repo", default=None, help="e.g. nyanko7/danbooru2023")
    hf.add_argument("--rev", default=None)
    hf.add_argument("--prefix", default=None, help="recent/ | original/ | 512px/ | images/")
    hf.add_argument("--shards", type=int, default=1)
    hf.add_argument("--images", type=int, default=0, help="stop after N stored images")
    hf.add_argument("--tags", choices=["db", "api", "none"], default="db")
    hf.add_argument("--keep-shards", action="store_true")
    hf.add_argument("--backend", choices=["wds", "tar"], default="wds",
                    help="wds streams samples; tar downloads the whole shard first")
    hf.add_argument("--pattern", default=None, help="glob inside the repo, e.g. 'recent/*.tar'")
    hf.add_argument("--list", action="store_true", help="list shards and exit")
    hf.add_argument("--ingest-metadata", action="store_true", help="stream posts.json into post_tags")
    hf.add_argument("--limit", type=int, default=0, help="row limit for --ingest-metadata")
    hf.set_defaults(func=cmd_hf)

    a = sub.add_parser("acquire", help="enumerate and download")
    a.add_argument("--pages", type=int, default=4)
    a.add_argument("--mode", choices=["historical", "incremental"], default="historical")
    a.add_argument("--tags", default=None)
    a.add_argument("--workers", type=int, default=4)
    a.add_argument("--reset-cursor", action="store_true")
    a.set_defaults(func=cmd_acquire)

    i = sub.add_parser("import-local", help="add a licensed image folder")
    i.add_argument("--path", required=True)
    i.add_argument("--license", default="operator-declared")
    i.add_argument("--evidence", default="operator declaration")
    i.set_defaults(func=cmd_import_local)

    pr = sub.add_parser("prepare", help="decode, bucket, caption")
    pr.add_argument("--limit", type=int, default=0)
    pr.add_argument("--workers", type=int, default=0)
    pr.set_defaults(func=cmd_prepare)

    pl = sub.add_parser("plan", help="what training would do, without a GPU")
    pl.set_defaults(func=cmd_plan)

    t = sub.add_parser("train", help="train one chunk")
    t.add_argument("--steps", type=int, default=0)
    t.add_argument("--no-eval", action="store_true")
    t.add_argument("--clip", action="store_true")
    t.add_argument("--backend", choices=["lora", "dit"], default=None)
    t.add_argument("--smoke", action="store_true",
                   help="DiT on random latents + a stub text encoder (no diffusers, no GPU)")
    t.set_defaults(func=cmd_train)

    dm = sub.add_parser("daemon", help="unattended trainer, controlled by train-control.json")
    dm.add_argument("--backend", choices=["lora", "dit"], default=None)
    dm.add_argument("--smoke", action="store_true")
    dm.add_argument("--steps", type=int, default=0, help="steps per chunk")
    dm.add_argument("--cycles", type=int, default=0, help="stop after N chunks (0 = forever)")
    dm.set_defaults(func=cmd_daemon)

    ct = sub.add_parser("control", help="start/pause the trainer daemon via its control file")
    ct.add_argument("action", choices=["start", "stop", "stop-now"])
    ct.set_defaults(func=cmd_control)

    rt = sub.add_parser("retag", help="fill tags for stored posts via the API (1 rps, resumable)")
    rt.add_argument("--limit", type=int, default=0)
    rt.set_defaults(func=cmd_retag)

    au = sub.add_parser("audit", help="dataset + training report, no GPU needed")
    au.add_argument("--json", default=None, help="also write the report as JSON")
    au.set_defaults(func=cmd_audit)

    e = sub.add_parser("eval", help="evaluate the newest checkpoint")
    e.add_argument("--clip", action="store_true")
    e.set_defaults(func=cmd_eval)

    db = sub.add_parser("dashboard", help="monitoring dashboard")
    db.add_argument("--port", type=int, default=8788)
    db.add_argument("--host", default="0.0.0.0")
    db.set_defaults(func=cmd_dashboard)

    s = sub.add_parser("serve", help="inference server for the best checkpoint")
    s.add_argument("--port", type=int, default=0)
    s.set_defaults(func=cmd_serve)

    lp = sub.add_parser("loop", help="unattended discovery + training loop")
    lp.add_argument("--source", choices=["api", "wds"], default="wds")
    lp.add_argument("--smoke", action="store_true")
    lp.add_argument("--backend", choices=["lora", "dit"], default=None)
    lp.add_argument("--steps", type=int, default=0, help="training steps per chunk")
    lp.add_argument("--min-new-samples", type=int, default=None,
                    help="new samples needed before another chunk")
    lp.add_argument("--cycles", type=int, default=0)
    lp.set_defaults(func=cmd_loop)

    st = sub.add_parser("status", help="print the database summary")
    st.set_defaults(func=cmd_status)

    mf = sub.add_parser("manifest", help="export the licensing manifest")
    mf.add_argument("--out", default=None)
    mf.set_defaults(func=cmd_manifests)
    return p


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    cfg = load(args.config)
    if args.data:
        cfg.data_dir = args.data
    return int(args.func(cfg, args) or 0)


if __name__ == "__main__":
    raise SystemExit(main())
