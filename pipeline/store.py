"""SQLite state. One file, WAL, one connection per thread.

Everything the pipeline knows is a row here, which is why an interrupted run
picks up where it stopped: the cursor, the sample status and the checkpoint
pointer all live in the database, not in a worker's memory.
"""

from __future__ import annotations

import json
import sqlite3
import threading
import time
from pathlib import Path
from typing import Any, Iterable, Sequence

SCHEMA = """
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
PRAGMA foreign_keys=ON;

CREATE TABLE IF NOT EXISTS posts (
    id            INTEGER PRIMARY KEY,
    md5           TEXT,
    rating        TEXT,
    score         INTEGER,
    source        TEXT,
    file_ext      TEXT,
    file_size     INTEGER,
    image_width   INTEGER,
    image_height  INTEGER,
    tag_general   TEXT,
    tag_artist    TEXT,
    tag_character TEXT,
    tag_copyright TEXT,
    tag_meta      TEXT,
    tag_count     INTEGER,
    created_at    TEXT,
    updated_at    TEXT,
    is_deleted    INTEGER DEFAULT 0,
    is_banned     INTEGER DEFAULT 0,
    is_flagged    INTEGER DEFAULT 0,
    is_pending    INTEGER DEFAULT 0,
    file_url      TEXT,
    status        TEXT NOT NULL DEFAULT 'new',
    reason        TEXT,
    license       TEXT,
    sha256        TEXT,
    path          TEXT,
    first_seen    TEXT NOT NULL,
    last_seen     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS posts_status ON posts(status);
CREATE INDEX IF NOT EXISTS posts_sha ON posts(sha256);
CREATE INDEX IF NOT EXISTS posts_seen ON posts(last_seen);

CREATE TABLE IF NOT EXISTS files (
    sha256     TEXT PRIMARY KEY,
    path       TEXT NOT NULL,
    bytes      INTEGER,
    width      INTEGER,
    height     INTEGER,
    posts      INTEGER DEFAULT 1,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS samples (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    post_id        INTEGER,
    sha256         TEXT NOT NULL,
    bucket         TEXT NOT NULL,
    width          INTEGER,
    height         INTEGER,
    caption        TEXT,
    tags           TEXT,
    aesthetic      REAL,
    caption_hash   TEXT,
    processed_path TEXT,
    status         TEXT NOT NULL DEFAULT 'pending',
    attempts       INTEGER DEFAULT 0,
    reason         TEXT,
    created_at     TEXT NOT NULL,
    ready_at       TEXT,
    UNIQUE(sha256, bucket)
);
CREATE INDEX IF NOT EXISTS samples_status ON samples(status);

CREATE TABLE IF NOT EXISTS post_tags (
    id            INTEGER PRIMARY KEY,
    rating        TEXT,
    score         INTEGER,
    md5           TEXT,
    image_width   INTEGER,
    image_height  INTEGER,
    tag_general   TEXT,
    tag_artist    TEXT,
    tag_character TEXT,
    tag_copyright TEXT,
    tag_meta      TEXT,
    tag_count     INTEGER
);

CREATE TABLE IF NOT EXISTS cursors (
    name       TEXT PRIMARY KEY,
    value      TEXT,
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS downloads (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    post_id INTEGER,
    url     TEXT,
    bytes   INTEGER,
    sha256  TEXT,
    result  TEXT,
    at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS manifest (
    post_id    INTEGER PRIMARY KEY,
    sha256     TEXT,
    artist     TEXT,
    license    TEXT,
    evidence   TEXT,
    source_url TEXT,
    stored_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS runs (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    kind     TEXT NOT NULL,
    status   TEXT NOT NULL,
    started  REAL NOT NULL,
    finished REAL,
    detail   TEXT
);

CREATE TABLE IF NOT EXISTS checkpoints (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id   INTEGER,
    step     INTEGER NOT NULL,
    path     TEXT NOT NULL,
    val_loss REAL,
    clip     REAL,
    is_best  INTEGER DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS metrics (
    ts    REAL NOT NULL,
    key   TEXT NOT NULL,
    value REAL
);
CREATE INDEX IF NOT EXISTS metrics_key ON metrics(key, ts);

CREATE TABLE IF NOT EXISTS kv (
    key   TEXT PRIMARY KEY,
    value TEXT
);

CREATE TABLE IF NOT EXISTS events (
    id   INTEGER PRIMARY KEY AUTOINCREMENT,
    ts   REAL NOT NULL,
    level TEXT NOT NULL,
    actor TEXT,
    message TEXT NOT NULL
);
"""


def now() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def stable_int(text: str) -> int:
    """A seed that depends on the content, not on the interpreter's hash salt."""
    import zlib

    return zlib.crc32(str(text).encode())


class Store:
    """Thread-safe accessor over one SQLite file."""

    def __init__(self, path: str | Path):
        self.path = str(path)
        Path(self.path).parent.mkdir(parents=True, exist_ok=True)
        self._local = threading.local()
        self._write_lock = threading.Lock()
        self._init()

    # ------------------------------------------------------------ plumbing --
    def conn(self) -> sqlite3.Connection:
        c = getattr(self._local, "conn", None)
        if c is None:
            c = sqlite3.connect(self.path, timeout=30.0, isolation_level=None)
            c.row_factory = sqlite3.Row
            c.execute("PRAGMA journal_mode=WAL")
            c.execute("PRAGMA synchronous=NORMAL")
            c.execute("PRAGMA busy_timeout=30000")
            self._local.conn = c
        return c

    def _init(self) -> None:
        with self._write_lock:
            self.conn().executescript(SCHEMA)
        self._migrate()

    def _migrate(self) -> None:
        """Add columns a newer pipeline needs to a database that predates them."""
        wanted = {
            "posts": {"tag_meta": "TEXT", "tag_count": "INTEGER"},
            "samples": {"tags": "TEXT", "aesthetic": "REAL"},
        }
        for table, columns in wanted.items():
            have = {row["name"] for row in self.query(f"PRAGMA table_info({table})")}
            for name, ddl in columns.items():
                if name not in have:
                    self.execute(f"ALTER TABLE {table} ADD COLUMN {name} {ddl}")
        # Rows written before ratings were normalised carry Danbooru's one-letter
        # codes and were excluded as "rating:g not allowed". Fix them once.
        for short, long in (("g", "general"), ("s", "sensitive"), ("q", "questionable"), ("e", "explicit")):
            self.execute("UPDATE posts SET rating=? WHERE rating=?", (long, short))
            self.execute("UPDATE post_tags SET rating=? WHERE rating=?", (long, short))
        # Every exclusion decided before that fix was decided against a one-letter
        # rating, so the verdict is void: re-queue it for the next pass, once.
        if not self.kv_get("migrated_ratings_v2"):
            self.execute(
                "UPDATE posts SET status='new', reason=NULL "
                "WHERE status='excluded' AND reason LIKE 'rating:%not allowed'"
            )
            self.kv_set("migrated_ratings_v2", True)

    def execute(self, sql: str, params: Sequence[Any] = ()) -> sqlite3.Cursor:
        with self._write_lock:
            return self.conn().execute(sql, params)

    def executemany(self, sql: str, rows: Iterable[Sequence[Any]]) -> None:
        with self._write_lock:
            self.conn().executemany(sql, rows)

    def query(self, sql: str, params: Sequence[Any] = ()) -> list[sqlite3.Row]:
        return list(self.conn().execute(sql, params).fetchall())

    def one(self, sql: str, params: Sequence[Any] = ()) -> sqlite3.Row | None:
        return self.conn().execute(sql, params).fetchone()

    def scalar(self, sql: str, params: Sequence[Any] = (), default: Any = 0) -> Any:
        row = self.one(sql, params)
        if row is None:
            return default
        value = row[0]
        return default if value is None else value

    # -------------------------------------------------------------- cursor --
    def cursor_get(self, name: str) -> str | None:
        row = self.one("SELECT value FROM cursors WHERE name=?", (name,))
        return row["value"] if row else None

    def cursor_set(self, name: str, value: str | int | None) -> None:
        self.execute(
            "INSERT INTO cursors(name,value,updated_at) VALUES(?,?,?) "
            "ON CONFLICT(name) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
            (name, None if value is None else str(value), now()),
        )

    # ----------------------------------------------------------------- kv ---
    def kv_get(self, key: str, default: Any = None) -> Any:
        row = self.one("SELECT value FROM kv WHERE key=?", (key,))
        if row is None:
            return default
        try:
            return json.loads(row["value"])
        except (TypeError, ValueError):
            return default

    def kv_set(self, key: str, value: Any) -> None:
        self.execute(
            "INSERT INTO kv(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            (key, json.dumps(value)),
        )

    # -------------------------------------------------------------- metrics --
    def metric(self, key: str, value: float) -> None:
        self.execute("INSERT INTO metrics(ts,key,value) VALUES(?,?,?)", (time.time(), key, float(value)))

    def metric_series(self, key: str, limit: int = 120) -> list[dict[str, float]]:
        rows = self.query(
            "SELECT ts,value FROM metrics WHERE key=? ORDER BY ts DESC LIMIT ?", (key, limit)
        )
        return [{"ts": r["ts"], "value": r["value"]} for r in reversed(rows)]

    # --------------------------------------------------------------- events --
    def event(self, level: str, actor: str, message: str) -> None:
        self.execute(
            "INSERT INTO events(ts,level,actor,message) VALUES(?,?,?,?)",
            (time.time(), level, actor, message),
        )

    def events(self, limit: int = 40) -> list[dict[str, Any]]:
        rows = self.query("SELECT * FROM events ORDER BY id DESC LIMIT ?", (limit,))
        return [dict(r) for r in rows]

    # ----------------------------------------------------------------- runs --
    def run_start(self, kind: str, detail: str = "") -> int:
        cur = self.execute(
            "INSERT INTO runs(kind,status,started,detail) VALUES(?,?,?,?)",
            (kind, "running", time.time(), detail),
        )
        return int(cur.lastrowid)

    def run_finish(self, run_id: int, status: str, detail: str = "") -> None:
        self.execute(
            "UPDATE runs SET status=?, finished=?, detail=? WHERE id=?",
            (status, time.time(), detail, run_id),
        )

    # ---------------------------------------------------------------- stats --
    def counts(self) -> dict[str, int]:
        out: dict[str, int] = {}
        for row in self.query("SELECT status, COUNT(*) AS n FROM posts GROUP BY status"):
            out[f"posts_{row['status']}"] = row["n"]
        for row in self.query("SELECT status, COUNT(*) AS n FROM samples GROUP BY status"):
            out[f"samples_{row['status']}"] = row["n"]
        out["files"] = self.scalar("SELECT COUNT(*) FROM files")
        out["manifest"] = self.scalar("SELECT COUNT(*) FROM manifest")
        out["checkpoints"] = self.scalar("SELECT COUNT(*) FROM checkpoints")
        return out

    def summary(self) -> dict[str, Any]:
        best = self.one(
            "SELECT step, path, val_loss, clip FROM checkpoints WHERE is_best=1 ORDER BY step DESC LIMIT 1"
        )
        latest = self.one("SELECT step, path, val_loss FROM checkpoints ORDER BY id DESC LIMIT 1")
        last_run = self.one("SELECT * FROM runs ORDER BY id DESC LIMIT 1")
        return {
            "counts": self.counts(),
            "best": dict(best) if best else None,
            "latest": dict(latest) if latest else None,
            "run": dict(last_run) if last_run else None,
            "steps_done": self.kv_get("steps_done", 0),
            "dataset_version": self.kv_get("dataset_version", 0),
            "cursor_posts": self.cursor_get("posts_before"),
            "ingest_rate": self.metric_series("ingest_per_min", 60),
            "train_loss": self.metric_series("train_loss", 200),
            "val_loss": self.metric_series("val_loss", 60),
            "events": self.events(25),
        }
