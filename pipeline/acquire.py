"""Acquisition worker.

Three jobs, in this order, every run:

  1. enumerate posts from the cursor and record their metadata,
  2. classify each one through the licensing gate (eligible / excluded + reason),
  3. download the eligible ones concurrently, hash them, and drop duplicates.

The cursor is `posts_before` for the historical walk and `posts_after` for the
incremental walk, so the same worker does the first pass and every later update
without a second code path. Downloads are deduplicated on the content hash, not
the post id: re-uploads and re-encodes of the same picture cost one row.
"""

from __future__ import annotations

import hashlib
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from . import store as store_mod
from .captions import caption_hash  # noqa: F401  (kept for callers importing from here)
from .config import Config
from .danbooru import DanbooruClient, DanbooruError
from .policy import LicensePolicy
from .policy import normalize_rating  # noqa: F401  (re-exported for sources)
from . import policy as policy_mod
from .store import Store


@dataclass
class AcquireStats:
    pages: int = 0
    seen: int = 0
    new: int = 0
    eligible: int = 0
    stored: int = 0
    duplicates: int = 0
    failed: int = 0
    excluded: dict[str, int] = field(default_factory=dict)
    bytes: int = 0
    seconds: float = 0.0

    def note_exclusion(self, reason: str) -> None:
        key = reason.split(":")[0]
        self.excluded[key] = self.excluded.get(key, 0) + 1

    def as_dict(self) -> dict[str, Any]:
        return {
            "pages": self.pages,
            "seen": self.seen,
            "new": self.new,
            "eligible": self.eligible,
            "stored": self.stored,
            "duplicates": self.duplicates,
            "failed": self.failed,
            "excluded": dict(sorted(self.excluded.items(), key=lambda kv: -kv[1])),
            "bytes": self.bytes,
            "seconds": round(self.seconds, 3),
        }


# Every metadata field the pipeline keeps, in the order of `_post_values`.
POST_COLUMNS = (
    "md5", "rating", "score", "source", "file_ext", "file_size",
    "image_width", "image_height", "tag_general", "tag_artist", "tag_character",
    "tag_copyright", "tag_meta", "tag_count", "created_at", "updated_at",
    "is_deleted", "is_banned", "is_flagged", "is_pending", "file_url",
)


def _post_values(post: dict[str, Any]) -> tuple[Any, ...]:
    return (
        post.get("md5"),
        policy_mod.normalize_rating(post.get("rating")),
        post.get("score"),
        post.get("source"),
        post.get("file_ext"),
        post.get("file_size"),
        post.get("image_width"),
        post.get("image_height"),
        post.get("tag_string_general"),
        post.get("tag_string_artist"),
        post.get("tag_string_character"),
        post.get("tag_string_copyright"),
        post.get("tag_string_meta"),
        post.get("tag_count"),
        post.get("created_at"),
        post.get("updated_at"),
        int(post.get("is_deleted") or 0),
        int(post.get("is_banned") or 0),
        int(post.get("is_flagged") or 0),
        int(post.get("is_pending") or 0),
        post.get("file_url"),
    )


def upsert_posts(store: Store, posts: list[dict[str, Any]], policy: LicensePolicy) -> tuple[int, int]:
    """Write metadata for a page. Returns (new_rows, eligible_rows).

    A row that was excluded can become eligible later — the policy mode changed,
    or a grant was added — so the status is re-derived for anything not already
    stored. A stored row is never demoted: its bytes and manifest row exist.
    """
    stamp = store_mod.now()
    new = 0
    eligible = 0
    sets = ", ".join(f"{c}=?" for c in POST_COLUMNS)
    for post in posts:
        pid = int(post["id"])
        decision = policy.evaluate(post)
        if decision.eligible:
            eligible += 1
        status = "queued" if decision.eligible else "excluded"
        values = _post_values(post)
        exists = store.one("SELECT status FROM posts WHERE id=?", (pid,))
        if exists:
            store.execute(
                f"UPDATE posts SET {sets}, last_seen=?, "
                "status=CASE WHEN posts.status='stored' THEN 'stored' ELSE ? END, "
                "reason=CASE WHEN posts.status='stored' THEN posts.reason ELSE ? END, "
                "license=CASE WHEN posts.status='stored' THEN posts.license ELSE ? END "
                "WHERE id=?",
                values + (stamp, status, decision.reason, decision.license, pid),
            )
            continue
        columns = (",").join(("id",) + POST_COLUMNS + ("status", "reason", "license", "first_seen", "last_seen"))
        placeholders = ",".join(["?"] * (len(POST_COLUMNS) + 6))
        store.execute(
            f"INSERT INTO posts({columns}) VALUES({placeholders})",
            (pid,) + values + (status, decision.reason, decision.license, stamp, stamp),
        )
        new += 1
    return new, eligible


def _sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def store_file(cfg: Config, store: Store, post: dict[str, Any], decision_license: str,
               evidence: str, data: bytes, sha: str) -> str:
    ext = str(post.get("file_ext") or "jpg").lower()
    path = cfg.raw_dir / f"{sha}.{ext}"
    if not path.exists():
        path.write_bytes(data)
    width = int(post.get("image_width") or 0)
    height = int(post.get("image_height") or 0)
    store.execute(
        "INSERT INTO files(sha256,path,bytes,width,height,posts,created_at) VALUES(?,?,?,?,?,1,?) "
        "ON CONFLICT(sha256) DO UPDATE SET posts=files.posts+1",
        (sha, str(path), len(data), width, height, store_mod.now()),
    )
    artist = (post.get("tag_string_artist") or "").split(" ")[0] if post.get("tag_string_artist") else None
    store.execute(
        "INSERT OR REPLACE INTO manifest(post_id,sha256,artist,license,evidence,source_url,stored_at) "
        "VALUES(?,?,?,?,?,?,?)",
        (
            int(post["id"]),
            sha,
            artist,
            decision_license,
            evidence,
            f"https://danbooru.donmai.us/posts/{post['id']}",
            store_mod.now(),
        ),
    )
    store.execute(
        "UPDATE posts SET status='stored', sha256=?, path=?, reason='granted' WHERE id=?",
        (sha, str(path), int(post["id"])),
    )
    store.execute(
        "INSERT INTO downloads(post_id,url,bytes,sha256,result,at) VALUES(?,?,?,?,?,?)",
        (int(post["id"]), post.get("file_url"), len(data), sha, "stored", store_mod.now()),
    )
    return sha


def acquire_page(cfg: Config, store: Store, client: DanbooruClient, policy: LicensePolicy,
                 posts: list[dict[str, Any]], stats: AcquireStats, pool: ThreadPoolExecutor) -> None:
    new, _ = upsert_posts(store, posts, policy)
    stats.new += new
    stats.seen += len(posts)

    jobs = []
    for post in posts:
        row = store.one("SELECT status, reason, license FROM posts WHERE id=?", (int(post["id"]),))
        if row is None:
            continue
        if row["status"] == "excluded":
            stats.note_exclusion(row["reason"] or "unknown")
            continue
        if row["status"] == "stored":
            continue
        if not post.get("file_url"):
            store.execute(
                "UPDATE posts SET status='excluded', reason='no_file_url' WHERE id=?", (int(post["id"]),)
            )
            stats.note_exclusion("no_file_url")
            continue
        stats.eligible += 1
        jobs.append(post)

    if not jobs:
        return

    limit = int(cfg.policy.max_file_mb * 1024 * 1024)
    futures = {}
    for post in jobs:
        futures[
            pool.submit(client.download, str(post["file_url"]), limit)
        ] = post

    for fut in as_completed(futures):
        post = futures[fut]
        pid = int(post["id"])
        try:
            data = fut.result()
        except (DanbooruError, OSError) as exc:
            stats.failed += 1
            store.execute(
                "UPDATE posts SET status='failed', reason=? WHERE id=?", (str(exc)[:120], pid)
            )
            store.execute(
                "INSERT INTO downloads(post_id,url,bytes,sha256,result,at) VALUES(?,?,?,?,?,?)",
                (pid, post.get("file_url"), 0, None, f"failed: {str(exc)[:80]}", store_mod.now()),
            )
            continue

        sha = _sha256(data)
        known = store.one("SELECT sha256 FROM files WHERE sha256=?", (sha,))
        row = store.one("SELECT license FROM posts WHERE id=?", (pid,))
        license_id = (row["license"] if row else None) or "unknown"
        if known:
            stats.duplicates += 1
            store.execute(
                "UPDATE posts SET status='stored', sha256=?, reason='duplicate' WHERE id=?", (sha, pid)
            )
            store.execute(
                "INSERT INTO downloads(post_id,url,bytes,sha256,result,at) VALUES(?,?,?,?,?,?)",
                (pid, post.get("file_url"), len(data), sha, "duplicate", store_mod.now()),
            )
            continue

        evidence = ""
        for grant in policy.grants:
            if grant.covers(post):
                evidence = grant.evidence
                break
        store_file(cfg, store, post, license_id, evidence, data, sha)
        stats.stored += 1
        stats.bytes += len(data)


def run(cfg: Config, store: Store, client: DanbooruClient, policy: LicensePolicy,
        max_pages: int = 4, mode: str = "historical", tags: str | None = None,
        download_workers: int = 4) -> AcquireStats:
    started = time.monotonic()
    stats = AcquireStats()
    cursor_name = "posts_before" if mode == "historical" else "posts_after"
    direction = "before" if mode == "historical" else "after"
    cursor_raw = store.cursor_get(cursor_name)
    cursor = int(cursor_raw) if cursor_raw not in (None, "") else None

    with ThreadPoolExecutor(max_workers=max(1, download_workers)) as pool:
        for page in client.iter_posts(cursor, direction=direction, max_pages=max_pages, tags=tags):
            stats.pages += 1
            acquire_page(cfg, store, client, policy, page.posts, stats, pool)
            if page.oldest_id is not None:
                cursor = page.oldest_id if direction == "before" else page.newest_id
                store.cursor_set(cursor_name, cursor)

    stats.seconds = time.monotonic() - started
    store.metric("ingest_per_min", (stats.new + stats.stored) / max(stats.seconds, 1e-6) * 60.0)
    store.event(
        "info",
        "acquire",
        f"{mode}: {stats.pages} pages, {stats.seen} seen, {stats.stored} stored, "
        f"{stats.duplicates} duplicates, {stats.failed} failed in {stats.seconds:.1f}s",
    )
    return stats
