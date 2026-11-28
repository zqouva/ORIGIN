"""Danbooru client: bounded concurrency, token-bucket pacing, resumable paging.

Read-only. It never writes to the site, never bypasses a limit, and backs off
when the API says to. `page=b<id>` is a stable cursor: it returns posts older
than `id`, so a crash mid-enumeration resumes from the last id written, not
from a page number that has shifted underneath it.

Credentials come from the environment (`DANBOORU_LOGIN` + `DANBOORU_API_KEY`)
and are never written to disk. Without them the client reads anonymously at a
slower pace, which is exactly what the API documentation asks for.
"""

from __future__ import annotations

import base64
import json
import os
import socket
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass
from typing import Any, Iterator

from .config import DanbooruConfig

USER_AGENT = "origin-pipeline/1.0 (unattended dataset builder)"


class RateLimiter:
    """Token bucket. One lock, no busy waiting, no drift."""

    def __init__(self, rate: float, burst: int):
        self.rate = max(0.05, rate)
        self.capacity = max(1.0, float(burst))
        self.tokens = self.capacity
        self.updated = time.monotonic()
        self._lock = threading.Lock()

    def acquire(self) -> float:
        with self._lock:
            now = time.monotonic()
            self.tokens = min(self.capacity, self.tokens + (now - self.updated) * self.rate)
            self.updated = now
            if self.tokens >= 1.0:
                self.tokens -= 1.0
                return 0.0
            wait = (1.0 - self.tokens) / self.rate
            self.tokens = 0.0
            self.updated = now + wait
        time.sleep(wait)
        return wait


@dataclass
class Page:
    posts: list[dict[str, Any]]
    oldest_id: int | None
    newest_id: int | None
    rate_header: dict[str, Any] | None
    elapsed: float


class DanbooruError(RuntimeError):
    pass


class DanbooruClient:
    def __init__(self, cfg: DanbooruConfig):
        self.cfg = cfg
        self.limiter = RateLimiter(cfg.requests_per_second, cfg.burst)
        self.login = os.environ.get("DANBOORU_LOGIN", "").strip()
        self.key = os.environ.get("DANBOORU_API_KEY", "").strip()
        self.authenticated = bool(self.login and self.key)
        self.requests = 0
        self.bytes = 0
        self._lock = threading.Lock()

    # ------------------------------------------------------------- transport
    def _headers(self) -> dict[str, str]:
        headers = {"User-Agent": USER_AGENT, "Accept": "application/json"}
        if self.authenticated:
            raw = f"{self.login}:{self.key}".encode()
            headers["Authorization"] = "Basic " + base64.b64encode(raw).decode()
        return headers

    def _open(self, url: str, accept: str = "application/json") -> tuple[int, bytes, dict[str, str]]:
        req = urllib.request.Request(url, headers={**self._headers(), "Accept": accept})
        with urllib.request.urlopen(req, timeout=self.cfg.timeout) as resp:
            body = resp.read()
            return resp.status, body, {k.lower(): v for k, v in resp.headers.items()}

    def get_json(self, url: str) -> tuple[Any, dict[str, str]]:
        attempt = 0
        while True:
            attempt += 1
            self.limiter.acquire()
            with self._lock:
                self.requests += 1
            try:
                status, body, headers = self._open(url)
                with self._lock:
                    self.bytes += len(body)
                return json.loads(body.decode("utf-8")), headers
            except urllib.error.HTTPError as exc:
                retry_after = float(exc.headers.get("Retry-After") or 0) if exc.headers else 0.0
                if exc.code in (429, 503, 502, 500) and attempt <= self.cfg.max_retries:
                    time.sleep(max(retry_after, min(2.0 ** attempt, 60.0)))
                    continue
                if exc.code == 401:
                    raise DanbooruError("401: check DANBOORU_LOGIN / DANBOORU_API_KEY") from exc
                raise DanbooruError(f"HTTP {exc.code} for {url}") from exc
            except (urllib.error.URLError, socket.timeout, TimeoutError) as exc:
                if attempt <= self.cfg.max_retries:
                    time.sleep(min(2.0 ** attempt, 30.0))
                    continue
                raise DanbooruError(f"network: {exc}") from exc
            except json.JSONDecodeError as exc:
                raise DanbooruError(f"not JSON from {url}") from exc

    # ------------------------------------------------------------------ paging
    def posts_url(self, page: str, limit: int | None = None, tags: str | None = None) -> str:
        params = {
            "limit": str(limit or self.cfg.page_limit),
            "page": page,
            "only": self.cfg.fields,
        }
        tag_query = (tags if tags is not None else self.cfg.tags).strip()
        if tag_query:
            params["tags"] = tag_query
        return f"{self.cfg.base_url.rstrip('/')}/posts.json?{urllib.parse.urlencode(params)}"

    def page(self, cursor: int | None, direction: str = "before", tags: str | None = None) -> Page:
        """One page. `before` walks down from a high id; `after` walks up."""
        started = time.monotonic()
        if cursor is None:
            page = "b999999999"
        else:
            page = f"{'b' if direction == 'before' else 'a'}{int(cursor)}"
        data, headers = self.get_json(self.posts_url(page, tags=tags))
        if not isinstance(data, list):
            raise DanbooruError(f"expected a list of posts, got {type(data).__name__}")
        posts = [p for p in data if isinstance(p, dict) and "id" in p]
        ids = [int(p["id"]) for p in posts]
        rate_header = None
        if headers.get("x-rate-limit"):
            try:
                rate_header = json.loads(headers["x-rate-limit"])
            except json.JSONDecodeError:
                rate_header = None
        return Page(
            posts=posts,
            oldest_id=min(ids) if ids else None,
            newest_id=max(ids) if ids else None,
            rate_header=rate_header,
            elapsed=time.monotonic() - started,
        )

    def iter_posts(
        self,
        start_cursor: int | None = None,
        direction: str = "before",
        max_pages: int = 0,
        tags: str | None = None,
        on_page=None,
    ) -> Iterator[Page]:
        """Walk the index. Stops on an empty page, so it terminates by itself."""
        cursor = start_cursor
        pages = 0
        while True:
            page = self.page(cursor, direction, tags)
            if not page.posts:
                return
            yield page
            pages += 1
            if on_page:
                on_page(page)
            if max_pages and pages >= max_pages:
                return
            cursor = page.oldest_id if direction == "before" else page.newest_id
            if cursor is None:
                return

    # ---------------------------------------------------------------- download
    def download(self, url: str, max_bytes: int) -> bytes:
        if not url.startswith(("https://", "http://")):
            raise DanbooruError(f"refusing non-http url: {url[:40]}")
        attempt = 0
        while True:
            attempt += 1
            self.limiter.acquire()
            with self._lock:
                self.requests += 1
            try:
                req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
                with urllib.request.urlopen(req, timeout=self.cfg.timeout) as resp:
                    declared = int(resp.headers.get("Content-Length") or 0)
                    if declared and declared > max_bytes:
                        raise DanbooruError(f"file larger than limit: {declared}")
                    chunks = []
                    total = 0
                    while True:
                        chunk = resp.read(262144)
                        if not chunk:
                            break
                        total += len(chunk)
                        if total > max_bytes:
                            raise DanbooruError(f"file larger than limit: {total}")
                        chunks.append(chunk)
                    with self._lock:
                        self.bytes += total
                    return b"".join(chunks)
            except urllib.error.HTTPError as exc:
                if exc.code in (429, 503, 502, 500) and attempt <= self.cfg.max_retries:
                    time.sleep(min(2.0 ** attempt, 60.0))
                    continue
                raise DanbooruError(f"HTTP {exc.code} downloading file") from exc
            except (urllib.error.URLError, socket.timeout, TimeoutError) as exc:
                if attempt <= self.cfg.max_retries:
                    time.sleep(min(2.0 ** attempt, 30.0))
                    continue
                raise DanbooruError(f"network: {exc}") from exc

    # ------------------------------------------------------------------- misc
    def stats(self) -> dict[str, Any]:
        return {
            "requests": self.requests,
            "bytes": self.bytes,
            "authenticated": self.authenticated,
            "rps": self.cfg.requests_per_second,
        }

    def probe(self) -> dict[str, Any]:
        data, headers = self.get_json(f"{self.cfg.base_url.rstrip('/')}/posts.json?limit=1")
        return {
            "ok": isinstance(data, list),
            "authenticated": self.authenticated,
            "rate": headers.get("x-rate-limit"),
            "user_agent": USER_AGENT,
        }
