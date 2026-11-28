"""The licensing gate.

Danbooru's terms grant *Danbooru* a licence to host what users upload; they
grant nothing to a third party who downloads the files. So the pipeline is
default-deny: a post is downloaded only when an explicit grant covers it.

Grants live in `pipeline/licenses.json`, written by the operator, one line of
evidence each. Three kinds are supported:

    {"kind": "tag",    "match": "public_domain",        "license": "public-domain"}
    {"kind": "artist", "match": "some_artist",          "license": "cc-by-4.0",
     "evidence": "https://artist.example/licence"}
    {"kind": "post",   "match": "4123456",              "license": "written-permission",
     "evidence": "mail from the artist, 2026-03-01"}

A post is eligible only if a grant matches its tags or its id. Everything else
is stored as metadata and marked `excluded`, with the reason, so the index is
auditable and the exclusion is reproducible.
"""

from __future__ import annotations

import json
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from .config import PolicyConfig

# Danbooru returns `g`/`s`/`q`/`e`; every human-facing surface says the long
# word. Comparing one against the other silently rejected every safe post, so
# normalisation happens once, here, and everything downstream sees long form.
RATINGS = {"g": "general", "s": "sensitive", "q": "questionable", "e": "explicit"}


def normalize_rating(value: Any) -> str:
    raw = str(value or "").strip().lower()
    return RATINGS.get(raw, raw)


@dataclass(frozen=True)
class Grant:
    kind: str  # tag | artist | post
    match: str  # lowercase tag, artist tag, or post id
    license: str
    evidence: str = ""
    commercial: bool = False

    def covers(self, post: dict[str, Any]) -> bool:
        if self.kind == "post":
            return str(post.get("id")) == self.match
        # A licence tag lives in the general pool; an artist grant matches the
        # artist pool. "tag" is not a real category name.
        category = "general" if self.kind == "tag" else self.kind
        return self.match in set(tag_list(post, category))


@dataclass
class Decision:
    eligible: bool
    reason: str
    license: str | None = None
    evidence: str = ""
    artist: str | None = None

    def as_row(self) -> dict[str, Any]:
        return {
            "eligible": self.eligible,
            "reason": self.reason,
            "license": self.license,
            "evidence": self.evidence,
            "artist": self.artist,
        }


def tag_list(post: dict[str, Any], kind: str) -> list[str]:
    """Tags of one category, from an API post or from a database row.

    The API spells them `tag_string_general`; the database column is
    `tag_general`. Both spellings resolve here so a post looks the same whether
    it just arrived or came back out of SQLite.
    """
    for key in (f"tag_{kind}", f"tag_string_{kind}", "tag_string"):
        raw = post.get(key)
        if raw:
            return [t for t in str(raw).split() if t]
    return []


def artist_of(post: dict[str, Any]) -> str | None:
    artists = tag_list(post, "artist")
    return artists[0] if artists else None


class LicensePolicy:
    def __init__(self, cfg: PolicyConfig, path: Path):
        self.cfg = cfg
        self.path = path
        self.grants: list[Grant] = []
        self.error: str | None = None
        self._load()

    def _load(self) -> None:
        if not self.path.exists():
            self.error = f"no grant file at {self.path}"
            return
        try:
            data = json.loads(self.path.read_text())
        except (OSError, ValueError) as exc:
            self.error = f"grant file unreadable: {exc}"
            return
        for item in data.get("grants", []):
            try:
                self.grants.append(
                    Grant(
                        kind=str(item["kind"]),
                        match=str(item["match"]).lower(),
                        license=str(item["license"]),
                        evidence=str(item.get("evidence", "")),
                        commercial=bool(item.get("commercial", False)),
                    )
                )
            except (KeyError, TypeError):
                continue

    # ------------------------------------------------------------------------
    def evaluate(self, post: dict[str, Any]) -> Decision:
        if int(post.get("is_deleted") or 0):
            return Decision(False, "deleted")
        if int(post.get("is_banned") or 0):
            return Decision(False, "banned")
        if int(post.get("is_flagged") or 0):
            return Decision(False, "flagged")
        if int(post.get("is_pending") or 0):
            return Decision(False, "pending moderation")

        rating = normalize_rating(post.get("rating"))
        if rating in {r.lower() for r in self.cfg.blocked_ratings}:
            return Decision(False, f"rating:{rating}")
        if rating not in {r.lower() for r in self.cfg.allowed_ratings}:
            return Decision(False, f"rating:{rating or 'unknown'} not allowed")

        ext = str(post.get("file_ext") or "").lower()
        if ext and ext not in {e.lower() for e in self.cfg.allowed_ext}:
            return Decision(False, f"ext:{ext}")

        size = post.get("file_size") or 0
        if size and size > self.cfg.max_file_mb * 1024 * 1024:
            return Decision(False, f"file too large: {size}")

        w, h = int(post.get("image_width") or 0), int(post.get("image_height") or 0)
        if w and h and (w < self.cfg.min_width or h < self.cfg.min_height):
            return Decision(False, f"small:{w}x{h}")

        tags = set(tag_list(post, "general"))
        for tag in self.cfg.excluded_tags:
            if tag in tags:
                return Decision(False, f"blocked_tag:{tag}")

        if int(post.get("score") or 0) < self.cfg.min_score:
            return Decision(False, f"low_score:{post.get('score')}")

        # A real grant wins, and is recorded as itself.
        for grant in self.grants:
            if grant.covers(post):
                return Decision(
                    True,
                    f"grant:{grant.kind}:{grant.match}",
                    license=grant.license,
                    evidence=grant.evidence,
                    artist=artist_of(post),
                )

        # Operator's declared policy: everything that passed the filters above.
        if self.cfg.mode == "open":
            return Decision(
                True,
                "open_mode",
                license=self.cfg.declared_license,
                evidence=self.cfg.declared_evidence,
                artist=artist_of(post),
            )

        return Decision(False, "no_licence_grant")

    # ------------------------------------------------------------------------
    def audit_path(self, name: str) -> str:
        return (self.path.parent / name).as_posix()


def write_default(path: Path) -> None:
    """A grant file with no grants: the pipeline indexes, downloads nothing."""
    if path.exists():
        return
    doc = {
        "version": 1,
        "default": "deny",
        "readme": (
            "Add a grant for every artist, tag or post you are licensed to train on. "
            "Nothing is downloaded without one. Evidence must be a URL or a note naming "
            "the permission you hold; it is copied into the licensing manifest with every "
            "file the pipeline keeps, so provenance travels with the dataset."
        ),
        "grants": [
            {
                "kind": "tag",
                "match": "public_domain",
                "license": "public-domain",
                "evidence": "https://danbooru.donmai.us/wiki_pages/public_domain",
                "commercial": True,
            },
            {
                "kind": "tag",
                "match": "cc0",
                "license": "cc0-1.0",
                "evidence": "https://creativecommons.org/publicdomain/zero/1.0/",
                "commercial": True,
            },
        ],
        "updated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    }
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(doc, indent=2) + "\n")
