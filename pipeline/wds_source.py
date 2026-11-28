"""WebDataset streaming from the Hub — the primary acquisition backend.

A tar shard does not have to be finished before it is useful. `webdataset` reads
a shard as a stream of samples, so the first image is available after the first
few hundred kilobytes, and stopping early costs nothing. That changes acquisition
from "download 8 TB" to "read as far as the disk and the clock allow, then
resume at the next sample".

Auth goes through a `pipe:` opener because a gated dataset needs a header and
`webdataset` has no header argument:

    pipe:curl -s -L -H "Authorization: Bearer $HF_TOKEN" <shard url>

One shard at a time, so the resume cursor is a shard index and the samples in
front of the cursor's position are skipped by content hash rather than
re-downloaded.

Samples are `{__key__: "0123/456789", <ext>: bytes, json: bytes}` when the shard
carries sidecars, and just the image when it does not. Tags come from the
sidecar, from `post_tags` (`ingest-metadata`), from a per-id API lookup, or not
at all — the caption then falls back to the trigger.
"""

from __future__ import annotations

import json
import os
import shlex
import time
from dataclasses import dataclass
from typing import Any, Iterator

from . import store as store_mod
from . import hf_source
from .config import Config
from .hf_source import IngestStats, TagSource, row_from_tags
from .policy import LicensePolicy, normalize_rating
from .store import Store

IMAGE_KEYS = ("webp", "jpg", "jpeg", "png", "gif", "bmp")


class WdsError(RuntimeError):
    pass


@dataclass
class ShardRef:
    url: str
    path: str
    size: int = 0


def _require(name: str, hint: str) -> Any:
    try:
        return __import__(name)
    except ImportError as exc:  # pragma: no cover - depends on host
        raise WdsError(f"`{name}` is not installed. {hint}") from exc


def token() -> str:
    """HF token from the environment. Never read from a file, never printed."""
    value = os.environ.get("HF_TOKEN") or os.environ.get("HUGGINGFACE_HUB_TOKEN") or ""
    if value.strip():
        return value.strip()
    try:
        from huggingface_hub import get_token

        found = get_token()
        return (found or "").strip()
    except Exception:
        return ""


def list_shards(repo: str, pattern: str, revision: str = "main") -> list[ShardRef]:
    """Resolve shard URLs the way the dataset card does, via HfFileSystem."""
    hub = _require("huggingface_hub", "pip install huggingface_hub")
    fs = hub.HfFileSystem(token=token() or None)
    root = f"datasets/{repo}"
    pattern = pattern.lstrip("/")
    try:
        paths = fs.glob(f"hf://{root}/{pattern}")
    except Exception as exc:
        raise WdsError(f"listing {repo} failed: {exc}") from exc
    refs: list[ShardRef] = []
    for path in sorted(p for p in paths if p.endswith(".tar")):
        resolved = fs.resolve_path(path)
        url = hub.hf_hub_url(resolved.repo_id, resolved.path_in_repo, repo_type="dataset",
                             revision=resolved.revision or revision)
        refs.append(ShardRef(url=url, path=resolved.path_in_repo))
    return refs


def open_shard(url: str, auth: str) -> Any:
    """One shard as a decoded WebDataset stream."""
    wds = _require("webdataset", "pip install webdataset")
    if auth:
        opener = f"pipe:curl -s -L -H {shlex.quote('Authorization: Bearer ' + auth)} {shlex.quote(url)}"
    else:
        opener = f"pipe:curl -s -L {shlex.quote(url)}"
    return wds.WebDataset(opener, shardshuffle=False, empty_check=False).decode()


def sample_image(sample: dict[str, Any]) -> tuple[bytes, str] | None:
    for key in IMAGE_KEYS:
        data = sample.get(key)
        if isinstance(data, (bytes, bytearray)):
            return bytes(data), ("jpeg" if key == "jpg" else key)
    return None


def sample_meta(sample: dict[str, Any]) -> dict[str, Any]:
    raw = sample.get("json")
    if not isinstance(raw, (bytes, bytearray)):
        return {}
    try:
        meta = json.loads(bytes(raw).decode("utf-8", errors="ignore"))
    except ValueError:
        return {}
    return meta if isinstance(meta, dict) else {}


def sample_id(sample: dict[str, Any], meta: dict[str, Any]) -> int | None:
    for key in ("id", "post_id", "danbooru_id"):
        value = meta.get(key)
        if isinstance(value, (int, str)) and str(value).isdigit():
            return int(value)
    stem = str(sample.get("__key__", "")).split("/")[-1]
    digits = "".join(ch for ch in stem if ch.isdigit())
    return int(digits) if digits else None


def row_from_meta(pid: int, ext: str, size: int, meta: dict[str, Any],
                  tags: dict[str, Any] | None) -> dict[str, Any]:
    """Fold a shard sidecar and/or a tag lookup into one API-shaped post row."""
    row = row_from_tags(pid, ext, size, tags)
    if not meta:
        return row
    general = meta.get("tag_string") or meta.get("tags")
    if isinstance(general, list):
        general = " ".join(str(t) for t in general)
    if general and not row.get("tag_string_general"):
        row["tag_string_general"] = str(general)
    for ours, theirs in (
        ("tag_string_artist", "artist"),
        ("tag_string_character", "character"),
        ("tag_string_copyright", "copyright"),
        ("tag_string_meta", "meta"),
    ):
        value = meta.get(theirs)
        if value and not row.get(ours):
            row[ours] = " ".join(value) if isinstance(value, list) else str(value)
    for ours, theirs in (("score", "score"), ("rating", "rating"), ("md5", "md5"),
                         ("image_width", "width"), ("image_height", "height")):
        value = meta.get(theirs)
        if value is None:
            continue
        if ours == "rating":
            # The sidecar is the authoritative rating for its own image.
            row["rating"] = normalize_rating(value)
        elif not row.get(ours):
            row[ours] = value
    if not row.get("tag_count") and row.get("tag_string_general"):
        row["tag_count"] = len(str(row["tag_string_general"]).split())
    return row


def ingest_stream(
    cfg: Config,
    store: Store,
    policy: LicensePolicy,
    shard: ShardRef,
    auth: str,
    tags: TagSource,
    stats: IngestStats,
    max_images: int = 0,
    tag_batch: int = 24,
    log_every: int = 40,
) -> None:
    """Consume one shard as a stream, gating and storing as samples arrive."""
    stored_hashes = {r["sha256"] for r in store.query("SELECT sha256 FROM files")}
    known_ids = {int(r["id"]) for r in store.query("SELECT id FROM posts WHERE status='stored'")}
    pending: list[tuple[dict[str, Any], dict[str, Any], bytes]] = []

    def flush() -> None:
        if not pending:
            return
        ids = [item[0]["id"] for item in pending]
        found = tags.get(ids)
        for meta_row, meta, data in pending:
            pid = int(meta_row["id"])
            row = row_from_meta(pid, meta_row["file_ext"], len(data), meta, found.get(pid))
            decision = policy.evaluate(row)
            if not decision.eligible:
                stats.note(decision.reason)
                store.execute(
                    "INSERT INTO posts(id,file_ext,file_size,rating,status,reason,first_seen,last_seen) "
                    "VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET status='excluded', "
                    "reason=excluded.reason",
                    (pid, meta_row["file_ext"], len(data), row.get("rating"), "excluded",
                     decision.reason, store_mod.now(), store_mod.now()),
                )
                continue
            sha = hf_source._sha256(data)
            if sha in stored_hashes:
                stats.duplicates += 1
                continue
            row["source_url"] = f"https://danbooru.donmai.us/posts/{pid}"
            hf_source._store(
                cfg, store, row, decision, data, sha,
                provenance={
                    "dataset": cfg.hf.repo,
                    "revision": cfg.hf.revision,
                    "shard": shard.path,
                    "source_url": row["source_url"],
                },
            )
            stored_hashes.add(sha)
            known_ids.add(pid)
            stats.stored += 1
            stats.bytes += len(data)
        pending.clear()

    stream = open_shard(shard.url, auth)
    for sample in stream:
        stats.members += 1
        pair = sample_image(sample)
        if pair is None:
            continue
        data, ext = pair
        meta = sample_meta(sample)
        pid = sample_id(sample, meta)
        if pid is None:
            stats.failed += 1
            continue
        stats.images += 1
        if pid in known_ids:
            stats.skipped += 1
            continue
        if len(data) > cfg.policy.max_file_mb * 1024 * 1024:
            stats.note("file too large")
            continue
        pending.append(({"id": pid, "file_ext": ext}, meta, data))
        # Never gather more than we still intend to store: one tag lookup per
        # pending image is the slow part when the tag source is the API.
        room = max_images - stats.stored if max_images else tag_batch
        if len(pending) >= max(1, min(tag_batch, room)):
            flush()
            if stats.members % log_every == 0:
                print(f"  {shard.path}: {stats.images} seen, {stats.stored} stored", flush=True)
                store.event("info", "wds",
                            f"{shard.path}: {stats.images} seen, {stats.stored} stored")
            if max_images and stats.stored >= max_images:
                flush()
                try:
                    stream.close()
                except Exception:
                    pass
                return
    flush()


def run(
    cfg: Config,
    store: Store,
    policy: LicensePolicy,
    tags: TagSource,
    max_shards: int = 1,
    max_images: int = 0,
    pattern: str | None = None,
) -> IngestStats:
    started = time.monotonic()
    stats = IngestStats()
    pattern = (pattern or cfg.hf.pattern).strip()
    refs = list_shards(cfg.hf.repo, pattern, cfg.hf.revision)
    if not refs:
        raise WdsError(f"no .tar shards matched hf://datasets/{cfg.hf.repo}/{pattern}")
    auth = token()
    if not auth:
        # Not fatal: an open repo streams without one, a gated repo errors below.
        store.event("warn", "wds", "no HF_TOKEN: gated datasets will refuse")
    # The cursor is a shard *path*, not a position: a positional cursor means
    # nothing once the caller filters to a different pattern (index 1 of a
    # one-shard list is the end of the list). Shards are processed whole, so the
    # last path seen is an exact resume point; duplicates cover a partial one.
    cursor = (store.kv_get("wds_cursor") or {}).get("path")
    remaining = refs
    if cursor:
        remaining = [r for r in refs if r.path > str(cursor)]
    if not remaining:
        raise WdsError(
            f"nothing left to ingest: {len(refs)} shards matched {pattern}, "
            f"cursor is already at {cursor}"
        )
    store.event("info", "wds",
                f"{len(refs)} shards for {cfg.hf.repo}/{pattern}, "
                f"{len(remaining)} after cursor {cursor}")

    for ref in remaining[:max_shards]:
        ingest_stream(cfg, store, policy, ref, auth, tags, stats, max_images=max_images)
        if stats.stored or stats.images:
            stats.shards += 1
            store.kv_set("wds_cursor", {"path": ref.path, "repo": cfg.hf.repo})
        store.event("info", "wds",
                    f"shard {ref.path}: {stats.stored} stored, {stats.duplicates} dup")
        if max_images and stats.stored >= max_images:
            break

    stats.seconds = time.monotonic() - started
    store.metric("wds_stored_per_min", stats.stored / max(stats.seconds, 1e-6) * 60.0)
    store.event("info", "wds",
                f"{stats.shards} shards, {stats.images} images, {stats.stored} stored, "
                f"{stats.duplicates} duplicates in {stats.seconds:.1f}s")
    return stats
