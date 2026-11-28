"""Local folders as a dataset source.

Two uses, one code path:

  * images you already hold a licence for (your own art, a bought pack, a CC0
    release) — the pipeline records your declared licence in the manifest and
    treats them exactly like acquired Danbooru files,
  * fixtures for a smoke test on a machine with no network.

The convention is the one every kohya-style trainer uses: `image.png` next to
`image.txt`, where the text file is the tag list. No sidecar means the tag list
is empty and the caption is the trigger plus the quality prefix.
"""

from __future__ import annotations

import hashlib
from pathlib import Path
from typing import Any

from . import store as store_mod
from .config import Config
from .store import Store

EXTS = {".png", ".jpg", ".jpeg", ".webp", ".bmp"}


def _next_local_id(store: Store) -> int:
    n = int(store.kv_get("local_next_id", 0)) + 1
    store.kv_set("local_next_id", n)
    return -n


def import_tree(cfg: Config, store: Store, root: Path, license_id: str,
                evidence: str = "operator declaration") -> dict[str, Any]:
    """Register every image under `root`. Files are kept where they are."""
    if not root.exists():
        raise FileNotFoundError(f"no such folder: {root}")
    added = 0
    duplicates = 0
    files = sorted(p for p in root.rglob("*") if p.suffix.lower() in EXTS and p.is_file())
    for path in files:
        data_hash = hashlib.sha256(path.read_bytes()).hexdigest()
        if store.one("SELECT sha256 FROM files WHERE sha256=?", (data_hash,)):
            duplicates += 1
            continue
        sidecar = path.with_suffix(".txt")
        tags = ""
        if sidecar.exists():
            tags = " ".join(
                line.strip().replace(" ", "_")
                for line in sidecar.read_text(encoding="utf-8", errors="ignore").splitlines()
                if line.strip() and not line.strip().startswith("#")
            )
        pid = _next_local_id(store)
        stamp = store_mod.now()
        store.execute(
            "INSERT INTO posts(id,md5,rating,score,source,file_ext,file_size,image_width,"
            "image_height,tag_general,tag_artist,tag_character,tag_copyright,created_at,updated_at,"
            "file_url,status,reason,license,sha256,path,first_seen,last_seen) "
            "VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            (
                pid,
                data_hash,
                "general",
                0,
                str(path),
                path.suffix.lstrip(".").lower(),
                path.stat().st_size,
                0,
                0,
                tags,
                "",
                "",
                "",
                stamp,
                stamp,
                "",
                "stored",
                "local_import",
                license_id,
                data_hash,
                str(path),
                stamp,
                stamp,
            ),
        )
        store.execute(
            "INSERT INTO files(sha256,path,bytes,width,height,posts,created_at) VALUES(?,?,?,?,?,1,?) "
            "ON CONFLICT(sha256) DO UPDATE SET posts=files.posts+1",
            (data_hash, str(path), path.stat().st_size, 0, 0, stamp),
        )
        store.execute(
            "INSERT OR REPLACE INTO manifest(post_id,sha256,artist,license,evidence,source_url,stored_at) "
            "VALUES(?,?,?,?,?,?,?)",
            (pid, data_hash, None, license_id, evidence, path.as_uri(), stamp),
        )
        added += 1
    store.event("info", "import", f"{added} images imported from {root} ({duplicates} duplicates)")
    return {"added": added, "duplicates": duplicates, "root": str(root), "license": license_id}
