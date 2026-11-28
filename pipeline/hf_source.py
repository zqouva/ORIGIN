"""HuggingFace dataset shards as the acquisition source.

Scraping Danbooru one post at a time is the slow way to get a corpus that
somebody already assembled. The `danbooru2023` mirrors on the Hub publish the
same images as tar shards, so acquisition becomes: list shards, stream a shard,
pull each member out of the tar.

Two repos, same member layout (`####/<id>.<ext>`):

    nyanko7/danbooru2023              open, MIT metadata, originals   (8 TB)
    KBlueLeaf/danbooru2023-webp-4Mpixel  gated: auto, 512px webp     (~64 GB)

The second is much smaller and needs a token plus accepting its terms on the
dataset page; the first needs nothing. `HF_TOKEN` is read from the environment
and never written anywhere.

Tags are not in the image shards. They come from one of three places:

    db    the `post_tags` table, filled by `pipeline ingest-metadata`
    api   a per-id lookup on Danbooru (rate limited, for small runs)
    none  caption is the trigger and the quality prefix only

Everything here is resumable per shard: the shard cursor is a row, and files are
deduplicated by content hash, so re-running a shard costs one tar read and no
new rows.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import tarfile
import time
import urllib.error
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Iterable, Iterator

from . import store as store_mod
from .config import HFConfig
from .danbooru import DanbooruClient, DanbooruError
from .policy import LicensePolicy, normalize_rating
from .store import Store

USER_AGENT = "origin-pipeline/1.1 (dataset shard ingest)"

MEMBER_RE = re.compile(r"^(?:\d+/)?(?P<id>\d+)\.(?P<ext>[A-Za-z0-9]+)$")
IMAGE_EXTS = {"webp", "jpg", "jpeg", "png", "gif", "bmp"}


class HubError(RuntimeError):
    pass


@dataclass
class Shard:
    path: str
    size: int

    @property
    def stem(self) -> str:
        return Path(self.path).stem


@dataclass
class IngestStats:
    shards: int = 0
    members: int = 0
    images: int = 0
    stored: int = 0
    duplicates: int = 0
    skipped: int = 0
    failed: int = 0
    excluded: dict[str, int] = field(default_factory=dict)
    bytes: int = 0
    seconds: float = 0.0

    def note(self, reason: str) -> None:
        key = reason.split(":")[0]
        self.excluded[key] = self.excluded.get(key, 0) + 1

    def as_dict(self) -> dict[str, Any]:
        return {
            "shards": self.shards,
            "members": self.members,
            "images": self.images,
            "stored": self.stored,
            "duplicates": self.duplicates,
            "skipped": self.skipped,
            "failed": self.failed,
            "excluded": dict(sorted(self.excluded.items(), key=lambda kv: -kv[1])),
            "bytes": self.bytes,
            "seconds": round(self.seconds, 3),
        }


def parse_member(name: str) -> tuple[int, str] | None:
    """`0123/456789.webp` -> (456789, 'webp'). None for anything else."""
    match = MEMBER_RE.match(name)
    if not match:
        return None
    ext = match.group("ext").lower()
    if ext not in IMAGE_EXTS:
        return None
    return int(match.group("id")), ext


# --------------------------------------------------------------------- hub ---


class Hub:
    def __init__(self, cfg: HFConfig):
        self.cfg = cfg
        self.repo = cfg.repo.strip("/")
        self.revision = cfg.revision
        self.token = os.environ.get(cfg.token_env, "").strip()
        self.requests = 0
        self.bytes = 0

    # ------------------------------------------------------------------ urls
    def api_url(self, path: str = "") -> str:
        base = f"https://huggingface.co/api/datasets/{self.repo}/tree/{self.revision}"
        return f"{base}/{path.strip('/')}" if path else base

    def resolve_url(self, path: str) -> str:
        return (
            f"https://huggingface.co/datasets/{self.repo}/resolve/{self.revision}/{path}"
        )

    def _headers(self, extra: dict[str, str] | None = None) -> dict[str, str]:
        headers = {"User-Agent": USER_AGENT}
        if self.token:
            headers["Authorization"] = f"Bearer {self.token}"
        if extra:
            headers.update(extra)
        return headers

    # ------------------------------------------------------------------ list
    def list_shards(self, prefix: str | None = None) -> list[Shard]:
        prefix = (prefix if prefix is not None else self.cfg.prefix).strip("/")
        url = self.api_url(prefix)
        try:
            req = urllib.request.Request(url, headers=self._headers())
            with urllib.request.urlopen(req, timeout=45) as resp:
                payload = json.loads(resp.read().decode())
        except urllib.error.HTTPError as exc:
            if exc.code in (401, 403):
                raise HubError(
                    f"{self.repo}/{prefix} is gated: accept its terms on the dataset page "
                    f"and set {self.cfg.token_env} in the environment"
                ) from exc
            raise HubError(f"listing {self.repo}/{prefix} failed: HTTP {exc.code}") from exc
        except (urllib.error.URLError, TimeoutError) as exc:
            raise HubError(f"listing {self.repo}/{prefix} failed: {exc}") from exc

        if isinstance(payload, dict):
            raise HubError(f"listing {self.repo}/{prefix} failed: {payload.get('error')}")
        shards = [
            Shard(path=entry["path"], size=int(entry.get("size") or 0))
            for entry in payload
            if entry.get("type") == "file" and entry["path"].endswith(".tar")
        ]
        shards.sort(key=lambda s: s.path)
        return shards

    # -------------------------------------------------------------- download
    def fetch(self, shard: Shard, dest: Path, retries: int = 4) -> Path:
        """Download one shard, resuming a partial file with a Range request."""
        dest.parent.mkdir(parents=True, exist_ok=True)
        have = dest.stat().st_size if dest.exists() else 0
        if shard.size and have >= shard.size:
            return dest
        attempt = 0
        while True:
            attempt += 1
            headers = self._headers()
            if have:
                headers["Range"] = f"bytes={have}-"
            try:
                req = urllib.request.Request(self.resolve_url(shard.path), headers=headers)
                with urllib.request.urlopen(req, timeout=self.cfg.timeout) as resp:
                    mode = "ab" if have and resp.status == 206 else "wb"
                    written = 0
                    with dest.open(mode) as out:
                        while True:
                            chunk = resp.read(1 << 20)
                            if not chunk:
                                break
                            out.write(chunk)
                            written += len(chunk)
                    self.bytes += written
                return dest
            except urllib.error.HTTPError as exc:
                if exc.code in (401, 403):
                    raise HubError(
                        f"{shard.path} is gated; accept the dataset terms and set "
                        f"{self.cfg.token_env}"
                    ) from exc
                if exc.code in (429, 500, 502, 503) and attempt <= retries:
                    time.sleep(min(2.0 ** attempt, 30.0))
                    have = dest.stat().st_size if dest.exists() else 0
                    continue
                raise HubError(f"download {shard.path}: HTTP {exc.code}") from exc
            except (urllib.error.URLError, TimeoutError, OSError) as exc:
                if attempt <= retries:
                    time.sleep(min(2.0 ** attempt, 20.0))
                    have = dest.stat().st_size if dest.exists() else 0
                    continue
                raise HubError(f"download {shard.path}: {exc}") from exc

    def stats(self) -> dict[str, Any]:
        return {"repo": self.repo, "revision": self.revision, "bytes": self.bytes,
                "authenticated": bool(self.token)}


# -------------------------------------------------------------------- tags ---


class TagSource:
    def get(self, ids: list[int]) -> dict[int, dict[str, Any]]:
        raise NotImplementedError


class NoTags(TagSource):
    def get(self, ids: list[int]) -> dict[int, dict[str, Any]]:
        return {}


class DbTags(TagSource):
    """Tags from `post_tags`, the table `ingest-metadata` fills."""

    def __init__(self, store: Store):
        self.store = store

    def get(self, ids: list[int]) -> dict[int, dict[str, Any]]:
        if not ids:
            return {}
        marks = ",".join("?" * len(ids))
        rows = self.store.query(
            f"SELECT * FROM post_tags WHERE id IN ({marks})", tuple(ids)
        )
        return {int(r["id"]): dict(r) for r in rows}


class ApiTags(TagSource):
    """Per-id lookup. Correct but rate limited; meant for small runs."""

    def __init__(self, client: DanbooruClient, budget: int = 400):
        self.client = client
        self.budget = budget

    def get(self, ids: list[int]) -> dict[int, dict[str, Any]]:
        out: dict[int, dict[str, Any]] = {}
        for pid in ids[: self.budget]:
            try:
                data, _ = self.client.get_json(f"{self.client.cfg.base_url.rstrip('/')}/posts/{pid}.json")
            except DanbooruError:
                continue
            if isinstance(data, dict) and "id" in data:
                out[int(data["id"])] = data
        return out


def row_from_tags(pid: int, ext: str, size: int, tags: dict[str, Any] | None) -> dict[str, Any]:
    """A post dict with whatever the tag source knows, in API spelling."""
    base: dict[str, Any] = {
        "id": pid,
        "file_ext": ext,
        "file_size": size,
        "md5": None,
        "rating": "general",
        "score": 0,
        "image_width": 0,
        "image_height": 0,
        "tag_string_general": "",
        "tag_string_artist": "",
        "tag_string_character": "",
        "tag_string_copyright": "",
        "tag_string_meta": "",
        "tag_count": 0,
        "is_deleted": 0,
        "is_banned": 0,
        "is_flagged": 0,
        "is_pending": 0,
    }
    if tags:
        base["rating"] = normalize_rating(tags.get("rating"))
        for key in (
            "md5", "rating", "score", "image_width", "image_height", "tag_string_general",
            "tag_string_artist", "tag_string_character", "tag_string_copyright",
            "tag_string_meta", "tag_count", "is_deleted", "is_banned", "is_flagged",
            "is_pending", "source",
        ):
            if tags.get(key) is not None:
                base[key] = tags[key]
    return base


# ------------------------------------------------------------------ ingest ---


def _sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def ingest_shard(
    cfg,
    store: Store,
    policy: LicensePolicy,
    shard_path: Path,
    hub: Hub,
    tags: TagSource,
    stats: IngestStats,
    max_images: int = 0,
    tag_batch: int = 32,
) -> None:
    """Stream one tar: gate each member, store the eligible bytes."""
    stored_hashes = {r["sha256"] for r in store.query("SELECT sha256 FROM files")}
    known_ids = {
        int(r["id"])
        for r in store.query("SELECT id FROM posts WHERE status='stored'")
    }
    pending: list[tuple[dict[str, Any], bytes]] = []

    def flush() -> None:
        if not pending:
            return
        ids = [p[0]["id"] for p in pending]
        found = tags.get(ids)
        for post, data in pending:
            pid = int(post["id"])
            row = row_from_tags(pid, post["file_ext"], len(data), found.get(pid))
            decision = policy.evaluate(row)
            if not decision.eligible:
                stats.note(decision.reason)
                store.execute(
                    "INSERT INTO posts(id,file_ext,file_size,rating,status,reason,first_seen,last_seen) "
                    "VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET status='excluded', "
                    "reason=excluded.reason",
                    (pid, post["file_ext"], len(data), normalize_rating(row.get("rating")),
                     "excluded",
                     decision.reason, store_mod.now(), store_mod.now()),
                )
                continue
            row["source_url"] = f"https://danbooru.donmai.us/posts/{pid}"
            sha = _sha256(data)
            if sha in stored_hashes:
                stats.duplicates += 1
                continue
            _store(
                cfg, store, row, decision, data, sha,
                provenance={
                    "dataset": hub.repo,
                    "revision": hub.revision,
                    "shard": shard_path.name,
                    "source_url": row["source_url"],
                },
            )
            stored_hashes.add(sha)
            known_ids.add(pid)
            stats.stored += 1
            stats.bytes += len(data)
        pending.clear()

    with tarfile.open(shard_path, "r:") as tar:
        for member in tar:
            stats.members += 1
            if not member.isfile():
                continue
            parsed = parse_member(member.name)
            if parsed is None:
                continue
            pid, ext = parsed
            stats.images += 1
            if pid in known_ids:
                stats.skipped += 1
                continue
            if member.size and member.size > cfg.policy.max_file_mb * 1024 * 1024:
                stats.note("file too large")
                continue
            handle = tar.extractfile(member)
            if handle is None:
                stats.failed += 1
                continue
            try:
                data = handle.read()
            except (tarfile.TarError, OSError):
                stats.failed += 1
                continue
            pending.append(({"id": pid, "file_ext": ext}, data))
            if len(pending) >= tag_batch:
                flush()
                if max_images and stats.stored >= max_images:
                    return
    flush()


def _store(cfg, store: Store, post: dict[str, Any], decision, data: bytes, sha: str,
           provenance: dict[str, Any]) -> None:
    """Write the bytes, the file row and the manifest row for one member."""
    ext = str(post.get("file_ext") or "webp").lower()
    path = cfg.raw_dir / f"{sha}.{ext}"
    if not path.exists():
        path.write_bytes(data)
    store.execute(
        "INSERT INTO files(sha256,path,bytes,width,height,posts,created_at) VALUES(?,?,?,?,?,1,?) "
        "ON CONFLICT(sha256) DO UPDATE SET posts=files.posts+1",
        (sha, str(path), len(data), int(post.get("image_width") or 0),
         int(post.get("image_height") or 0), store_mod.now()),
    )
    # The post row is the join key for preprocess; upsert it with its tags.
    store.execute(
        "INSERT INTO posts(id,md5,rating,score,source,file_ext,file_size,image_width,image_height,"
        "tag_general,tag_artist,tag_character,tag_copyright,tag_meta,tag_count,created_at,updated_at,"
        "is_deleted,is_banned,is_flagged,is_pending,file_url,status,reason,license,sha256,path,"
        "first_seen,last_seen) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) "
        "ON CONFLICT(id) DO UPDATE SET status='stored', reason=excluded.reason, license=excluded.license, "
        "sha256=excluded.sha256, path=excluded.path, tag_general=excluded.tag_general, "
        "tag_artist=excluded.tag_artist, tag_character=excluded.tag_character, "
        "tag_copyright=excluded.tag_copyright, tag_meta=excluded.tag_meta, last_seen=excluded.last_seen",
        (
            int(post["id"]), post.get("md5"),
            normalize_rating(post.get("rating")) or "general",
            int(post.get("score") or 0), provenance.get("dataset"),
            ext, len(data), int(post.get("image_width") or 0), int(post.get("image_height") or 0),
            post.get("tag_string_general"), post.get("tag_string_artist"),
            post.get("tag_string_character"), post.get("tag_string_copyright"),
            post.get("tag_string_meta"), int(post.get("tag_count") or 0),
            "", "", 0, 0, 0, 0, provenance.get("source_url"),
            "stored", decision.reason, decision.license, sha, str(path),
            store_mod.now(), store_mod.now(),
        ),
    )
    artist = (post.get("tag_string_artist") or "").split(" ")[0] or None
    store.execute(
        "INSERT OR REPLACE INTO manifest(post_id,sha256,artist,license,evidence,source_url,stored_at) "
        "VALUES(?,?,?,?,?,?,?)",
        (int(post["id"]), sha, artist, decision.license,
         f"{decision.evidence} · {provenance.get('dataset')}@{provenance.get('revision')}",
         provenance.get("source_url"), store_mod.now()),
    )


def run(
    cfg,
    store: Store,
    hub: Hub,
    policy: LicensePolicy,
    tags: TagSource,
    max_shards: int = 1,
    max_images: int = 0,
    prefix: str | None = None,
    keep_shards: bool | None = None,
) -> IngestStats:
    started = time.monotonic()
    stats = IngestStats()
    shards = hub.list_shards(prefix)
    if not shards:
        raise HubError(f"no .tar shards under {hub.repo}/{prefix or cfg.hf.prefix}")

    start = int(store.cursor_get("hf_shard") or 0)
    keep = cfg.hf.keep_shards if keep_shards is None else keep_shards
    store.event(
        "info", "hf",
        f"{len(shards)} shards in {hub.repo}/{prefix or cfg.hf.prefix}, resuming at index {start}",
    )

    for index in range(start, min(len(shards), start + max_shards)):
        shard = shards[index]
        dest = cfg.cache_dir / "shards" / shard.path.replace("/", "__")
        try:
            hub.fetch(shard, dest)
        except HubError as exc:
            store.event("error", "hf", str(exc))
            raise
        ingest_shard(cfg, store, policy, dest, hub, tags, stats, max_images=max_images)
        stats.shards += 1
        store.cursor_set("hf_shard", index + 1)
        if not keep and dest.exists():
            try:
                dest.unlink()
            except OSError:
                pass
        store.event(
            "info", "hf",
            f"shard {index} {shard.path}: {stats.stored} stored, {stats.duplicates} dup so far",
        )
        if max_images and stats.stored >= max_images:
            break

    stats.seconds = time.monotonic() - started
    store.metric("hf_stored_per_min", stats.stored / max(stats.seconds, 1e-6) * 60.0)
    store.event(
        "info", "hf",
        f"{stats.shards} shards, {stats.images} images, {stats.stored} stored, "
        f"{stats.duplicates} duplicates in {stats.seconds:.1f}s",
    )
    return stats


def ingest_metadata(cfg, store: Store, hub: Hub, limit: int = 0, chunk_bytes: int = 8 << 20) -> dict[str, Any]:
    """Stream `metadata/posts.json` into `post_tags`.

    The file is one enormous JSON array, so it is read as a byte stream and split
    at top-level object boundaries — no 20 GB in memory, and the byte offset is
    the resume cursor. Tags are the only reason this exists: the image shards do
    not carry them.
    """
    path = cfg.hf.metadata_path
    dest = cfg.cache_dir / "shards" / Path(path).name
    shard = Shard(path=path, size=0)
    hub.fetch(shard, dest)

    offset = int(store.cursor_get("hf_metadata_offset") or 0)
    written = 0
    buf = ""
    depth = 0
    in_string = False
    escaped = False
    start = -1

    def write(obj: dict[str, Any]) -> None:
        nonlocal written
        store.execute(
            "INSERT OR REPLACE INTO post_tags(id,rating,score,md5,image_width,image_height,"
            "tag_general,tag_artist,tag_character,tag_copyright,tag_meta,tag_count) "
            "VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
            (
                int(obj["id"]), obj.get("rating"), obj.get("score"), obj.get("md5"),
                obj.get("image_width"), obj.get("image_height"),
                obj.get("tag_string_general"), obj.get("tag_string_artist"),
                obj.get("tag_string_character"), obj.get("tag_string_copyright"),
                obj.get("tag_string_meta"), obj.get("tag_count"),
            ),
        )
        written += 1

    with dest.open("rb") as fh:
        fh.seek(offset)
        while True:
            raw = fh.read(chunk_bytes)
            if not raw:
                break
            buf += raw.decode("utf-8", errors="ignore")
            i = 0
            while i < len(buf):
                ch = buf[i]
                if in_string:
                    if escaped:
                        escaped = False
                    elif ch == "\\":
                        escaped = True
                    elif ch == '"':
                        in_string = False
                elif ch == '"':
                    in_string = True
                elif ch == "{":
                    if depth == 0:
                        start = i
                    depth += 1
                elif ch == "}":
                    depth -= 1
                    if depth == 0 and start >= 0:
                        try:
                            written_obj = json.loads(buf[start : i + 1])
                            if isinstance(written_obj, dict) and "id" in written_obj:
                                write(written_obj)
                        except ValueError:
                            pass
                        buf = buf[i + 1 :]
                        start = -1
                        i = 0
                        if limit and written >= limit:
                            store.cursor_set("hf_metadata_offset", offset)
                            return {"rows": written, "offset": offset}
                        continue
                i += 1
            offset += len(raw)
            store.cursor_set("hf_metadata_offset", offset)

    store.event("info", "hf", f"metadata: {written} rows into post_tags")
    return {"rows": written, "offset": offset}
