"""Tags in, training caption out.

Danbooru's tags are already a caption vocabulary — that is the whole reason the
site is useful as a dataset. This module does the four things that turn them
into something a text encoder can learn from:

  * drop the tags that describe the *file* rather than the picture
    (`highres`, `commentary`, `translation_request`) — they teach nothing and
    they leak across every sample,
  * turn underscores into spaces, because the text encoder was trained on prose,
  * add the trigger token and a quality prefix at the front, so the adapter can
    be called by name and the model keeps its own notion of a good picture,
  * keep the order deterministic, so the same post always produces the same
    caption and a caption change is a real change (`caption_hash`).
"""

from __future__ import annotations

import hashlib
from typing import Any, Iterable

from .config import PreprocessConfig
from .policy import tag_list


def _clean(tag: str) -> str:
    return tag.replace("_", " ").strip()


def build_caption(post: dict[str, Any], cfg: PreprocessConfig) -> str:
    drop = {t.lower() for t in cfg.drop_tags}
    parts: list[str] = []

    def add(tags: Iterable[str]) -> None:
        for tag in tags:
            low = tag.lower()
            if low in drop or low.startswith("rating:"):
                continue
            text = _clean(tag)
            if text and text not in parts:
                parts.append(text)

    add(tag_list(post, "character"))
    add(tag_list(post, "general"))
    copyrights = tag_list(post, "copyright")
    if copyrights:
        add([f"from {c}" for c in copyrights])
    artists = tag_list(post, "artist")
    if artists:
        add([f"by {a}" for a in artists])

    if len(parts) > cfg.max_caption_tags:
        parts = parts[: cfg.max_caption_tags]

    head = [t for t in (cfg.trigger, cfg.quality_prefix) if t]
    return ", ".join(head + parts)


def caption_hash(caption: str) -> str:
    return hashlib.sha256(caption.encode("utf-8")).hexdigest()[:16]


def main_tags(post: dict[str, Any], limit: int = 8) -> list[str]:
    """The tags worth showing in a dashboard row."""
    return [_clean(t) for t in tag_list(post, "general")[:limit]]
