"""Danbooru metadata in, (prompt, tag set) pairs out.

The hard part of this task is not the model, it is the pairs. Danbooru has
tags and no captions, so there is no "what the user typed" to supervise on.
There are two honest ways to get one:

  * **Reveal.** Show the model a fraction of the real tags, written as prose.
    The target is the rest of the real tag set. Nothing is invented: every
    target tag is a tag a human actually applied to that post, and the model is
    graded on tags it was not shown. This is what `render_prompt` does, and it
    is how the whole corpus is built with no caption model in the loop.
  * **Rewrite.** Use a strong captioner to describe the image, and learn
    caption -> tags. Higher ceiling, and it inherits the captioner's blindness
    to exactly the long-tail tags the whole exercise is about.

This module takes the first path. `reveal` controls the difficulty: 0.30 means
the prompt names three tenths of the tags and the model has to supply the rest
from co-occurrence alone, propped up by the PRTD prior.

Prompts are written the way a person writes, not the way a database stores:
underscores to spaces, `rating:` and file-status tags dropped, synonyms for the
mechanical tags, and a shuffling of clause order so the model cannot learn "the
first tag is the answer".
"""

from __future__ import annotations

import json
import random
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Iterable, Iterator, Sequence

__all__ = [
    "Pair",
    "Post",
    "build_pairs",
    "build_vocab",
    "encode_documents",
    "read_jsonl",
    "read_tag_lines",
    "render_prompt",
    "synthetic_posts",
]

# Tags that describe the upload, not the picture. They are in nearly every row,
# so leaving them in teaches one constant and wastes positions in the target.
DROP = {
    "highres", "absurdres", "lowres", "bad_id", "commentary", "commentary_request",
    "translation_request", "partial_commentary", "english_commentary",
    "artist_name", "signature", "watermark", "web_address", "scan", "jpeg_artifacts",
    "official_art", "game_cg", "twitter_username", "dated", "variant_set",
}

# Mechanical tags read badly as prose. Not a complete map — enough that the
# prompt is a sentence a person could have typed.
_SOFT = {
    "1girl": "a girl",
    "2girls": "two girls",
    "3girls": "three girls",
    "1boy": "a boy",
    "2boys": "two boys",
    "multiple_girls": "several girls",
    "solo": "on her own",
    "solo_focus": "the main subject",
    "looking_at_viewer": "looking at the viewer",
    "from_above": "seen from above",
    "from_below": "seen from below",
    "from_side": "seen from the side",
    "from_behind": "seen from behind",
    "upper_body": "from the waist up",
    "lower_body": "from the waist down",
    "full_body": "full figure",
    "cowboy_shot": "mid-thigh up",
}

_LEADS = [
    "anime illustration of {body}",
    "{body}",
    "a drawing of {body}",
    "anime art, {body}",
    "please draw {body}",
    "picture of {body}",
]

_JOIN = [" with ", ", ", " and ", " in ", " near ", ", "]
_TAIL = ["", ", high quality", ", detailed", ", clean lines", ""]


@dataclass
class Post:
    """One Danbooru row, reduced to what this task can use."""

    tags: list[str]
    rating: str = ""
    post_id: int = 0

    def cleaned(self, drop: Iterable[str] = DROP) -> list[str]:
        drop = set(drop)
        out: list[str] = []
        seen: set[str] = set()
        for tag in self.tags:
            tag = tag.strip().lower()
            if not tag or tag in drop or tag in seen:
                continue
            seen.add(tag)
            out.append(tag)
        return out


@dataclass
class Pair:
    prompt: str
    tags: list[str]
    revealed: list[str] = field(default_factory=list)

    @property
    def hidden(self) -> list[str]:
        revealed = set(self.revealed)
        return [t for t in self.tags if t not in revealed]


# ------------------------------------------------------------------ reading --


def read_tag_lines(path: str | Path) -> Iterator[Post]:
    """One post per line, comma separated tags. The fixture format."""
    with open(path, "r", encoding="utf-8") as fh:
        for i, line in enumerate(fh):
            tags = [t.strip() for t in line.split(",") if t.strip()]
            if tags:
                yield Post(tags=tags, post_id=i)


def read_jsonl(path: str | Path, limit: int = 0, rating: str = "") -> Iterator[Post]:
    """Danbooru post rows as JSON lines.

    Accepts the shapes that actually exist in the wild: `tag_string_general`
    style columns (API / CSV export converted to JSON), a single `tags` list,
    or `tag_string` whitespace-separated. Unknown keys are ignored rather than
    guessed at.
    """
    seen = 0
    with open(path, "r", encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if not line:
                continue
            row = json.loads(line)
            tags: list[str] = []
            for key in ("tag_string_general", "tag_string_character", "tag_string_copyright",
                        "tag_string_artist", "tag_string_meta"):
                val = row.get(key) or ""
                if isinstance(val, str):
                    tags.extend(val.split())
            if not tags:
                val = row.get("tags") or row.get("tag_string") or ""
                if isinstance(val, str):
                    tags.extend(val.replace(",", " ").split())
                elif isinstance(val, list):
                    tags.extend(str(t) for t in val)
            if not tags:
                continue
            r = str(row.get("rating") or "")
            if rating and r != rating:
                continue
            yield Post(tags=tags, rating=r, post_id=int(row.get("id") or 0))
            seen += 1
            if limit and seen >= limit:
                return


def synthetic_posts(n: int = 512, seed: int = 7) -> list[Post]:
    """A tiny stand-in corpus so the pipeline can be exercised with no download.

    Not a substitute for real data and never used for a reported number: it
    exists so `build -> train --smoke` runs in a CI box.
    """
    rng = random.Random(seed)
    subjects = ["1girl", "1boy", "2girls", "1girl", "1girl"]
    hair = ["long_hair", "short_hair", "blue_hair", "blonde_hair", "twin_tails", "ponytail"]
    eyes = ["blue_eyes", "red_eyes", "green_eyes", "closed_eyes"]
    face = ["smile", "open_mouth", "blush", "serious", "looking_at_viewer"]
    scene = ["outdoors", "indoors", "city", "night", "rain", "forest", "ocean", "school"]
    light = ["rim_light", "soft_lighting", "backlighting", "neon_lights", "depth_of_field"]
    clothes = ["school_uniform", "serafuku", "jacket", "dress", "thighhighs", "scarf"]
    frame = ["upper_body", "full_body", "cowboy_shot", "portrait", "from_side"]
    prop = ["umbrella", "sword", "book", "flower", "ribbon", "hat", "cat"]
    posts: list[Post] = []
    for i in range(n):
        tags = [rng.choice(subjects), rng.choice(hair), rng.choice(eyes),
                rng.choice(face), rng.choice(scene), rng.choice(light),
                rng.choice(frame)]
        if rng.random() < 0.7:
            tags.append(rng.choice(clothes))
        if rng.random() < 0.45:
            tags.append(rng.choice(prop))
        if rng.random() < 0.3:
            tags.append(rng.choice(prop))
        tags.append("rating:" + rng.choice("sgqe"))
        tags.append("highres")
        posts.append(Post(tags=tags, rating=tags[-2][-1], post_id=i))
    return posts


# ------------------------------------------------------------------ shaping --


def build_vocab(posts: Iterable[Post], min_count: int = 5, max_size: int = 20_000) -> list[str]:
    """The tag vocabulary, most frequent first, long tail cut off.

    The cutoff is a real decision, not a formality: every tag kept is one more
    row in the output layer and one more class the model has to separate. Tails
    below `min_count` are unlearnable anyway — a tag seen four times cannot be
    predicted from text, only memorised.
    """
    counts: dict[str, int] = {}
    for post in posts:
        for tag in post.cleaned():
            counts[tag] = counts.get(tag, 0) + 1
    keep = [(t, c) for t, c in counts.items() if c >= min_count]
    keep.sort(key=lambda kv: (-kv[1], kv[0]))
    return [t for t, _ in keep[:max_size]]


def encode_documents(posts: Iterable[Post], vocab: Sequence[str], min_tags: int = 4
                     ) -> list[list[int]]:
    """Post tag sets as sorted unique index lists, restricted to the vocabulary."""
    index = {tag: i for i, tag in enumerate(vocab)}
    docs: list[list[int]] = []
    for post in posts:
        ids = sorted({index[t] for t in post.cleaned() if t in index})
        if len(ids) >= min_tags:
            docs.append(ids)
    return docs


def _humanise(tag: str) -> str:
    if tag in _SOFT:
        return _SOFT[tag]
    if tag.startswith("rating:"):
        return ""
    return tag.replace("_", " ")


def render_prompt(tags: Sequence[str], rng: random.Random, reveal: float = 0.32,
                  max_clauses: int = 9) -> tuple[str, list[str]]:
    """Turn part of a tag set into a sentence. Returns (prompt, revealed tags).

    Clauses are ordered by nothing in particular on purpose. If the reveal were
    ordered by the tag's rank in the post, the model could learn position
    instead of meaning, and position does not survive a real user.
    """
    if not tags:
        return ("anime illustration", [])
    names = [_humanise(t) for t in tags]
    keep = [(t, n) for t, n in zip(tags, names) if n]
    if not keep:
        return ("anime illustration", [])
    rng.shuffle(keep)
    k = max(2, min(len(keep), round(len(keep) * reveal), max_clauses))
    chosen = keep[:k]
    clauses = [name for _, name in chosen]
    body = clauses[0]
    for clause in clauses[1:]:
        body += rng.choice(_JOIN) + clause
    prompt = rng.choice(_LEADS).format(body=body) + rng.choice(_TAIL)
    prompt = re.sub(r"\s+", " ", prompt).strip()
    return prompt, [tag for tag, _ in chosen]


def build_pairs(posts: Sequence[Post], reveal: float = 0.32, seed: int = 0,
                min_tags: int = 4) -> list[Pair]:
    rng = random.Random(seed)
    out: list[Pair] = []
    for post in posts:
        tags = post.cleaned()
        if len(tags) < min_tags:
            continue
        prompt, revealed = render_prompt(tags, rng, reveal=reveal)
        out.append(Pair(prompt=prompt, tags=tags, revealed=revealed))
    return out
