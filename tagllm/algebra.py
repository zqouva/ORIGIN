"""Tag sets as boolean expressions.

A flat tag list says only which tags are present. It cannot say that two tags
are alternatives, that one is excluded, or that one is already implied by the
rest. Three things follow from writing the target as an expression instead:

  * **It is checkable.** `expand()` runs the expression and returns a set, so a
    malformed or contradictory output is caught by the evaluator instead of
    being passed to an image model and quietly ignored.
  * **Alternatives survive.** `(long_hair | twin_tails)` is one decision with
    two legal answers. A flat list cannot express "either of these", so the
    decoder has to commit to one and loses the other.
  * **Implied tags are dropped.** `closure()` puts them back. On real Danbooru
    data a large share of any tag set is implied by a handful of hub tags, so
    the expression is the same set written in fewer decisions.

Grammar, deliberately tiny:

    expr   := term ( "&" term )*
    term   := "(" expr ( "|" expr )* ")" | "!"? TAG

`!` binds to one tag and means "exclude", never a De Morgan rewrite: the
positive and negative halves of a selection are kept apart. That is all the
image-model side can use anyway — it takes a prompt and a negative prompt.

`compress()` is the only writer, and `expand()` is the only reader, so the
round-trip `closure(expand(compress(T).text)) == T` is a property, not a hope.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from typing import Iterable, Mapping, Sequence

__all__ = [
    "Compression",
    "ExpressionError",
    "Selection",
    "closure",
    "compress",
    "expand",
    "token_count",
]

_TOKEN = re.compile(r"\s*(\(|\)|\||&|!|[^\s()|&!]+)")


class ExpressionError(ValueError):
    """Raised when an expression cannot be parsed."""


@dataclass(frozen=True)
class Selection:
    """The two halves of a tag expression, after evaluation."""

    positive: frozenset[str] = frozenset()
    negative: frozenset[str] = frozenset()

    def __or__(self, other: "Selection") -> "Selection":
        return Selection(self.positive | other.positive, self.negative | other.negative)

    def __and__(self, other: "Selection") -> "Selection":
        return Selection(self.positive | other.positive, self.negative | other.negative)

    def as_prompt(self) -> str:
        """The positive tags, sorted, ready for an image model."""
        return ", ".join(sorted(self.positive))


def _tokens(text: str) -> list[str]:
    out: list[str] = []
    pos = 0
    while pos < len(text):
        match = _TOKEN.match(text, pos)
        if match is None:
            if text[pos:].strip():
                raise ExpressionError(f"unexpected input at offset {pos}: {text[pos:pos + 16]!r}")
            break
        out.append(match.group(1))
        pos = match.end()
    return out


def expand(text: str) -> Selection:
    """Evaluate a tag expression.

    `&` and `|` deliberately behave the same way on the result: both mean "all
    of these tags apply". The difference is what a *reader* learns — `|` marks a
    slot where one of several answers was acceptable — and what the sampler can
    do with it. Collapsing them here keeps `expand` total: no expression the
    grammar accepts can fail to evaluate.
    """
    toks = _tokens(text)
    pos = 0

    def peek() -> str | None:
        return toks[pos] if pos < len(toks) else None

    def parse_expr() -> Selection:
        nonlocal pos
        acc = parse_term()
        while peek() == "&":
            pos += 1
            acc = acc & parse_term()
        return acc

    def parse_term() -> Selection:
        nonlocal pos
        acc = parse_atom()
        while peek() == "|":
            pos += 1
            acc = acc | parse_atom()
        return acc

    def parse_atom() -> Selection:
        nonlocal pos
        tok = peek()
        if tok is None:
            raise ExpressionError("expression ended where a tag was expected")
        if tok == "(":
            pos += 1
            inner = parse_expr()
            if peek() != ")":
                raise ExpressionError("unbalanced '('")
            pos += 1
            return inner
        if tok == "!":
            pos += 1
            tag = parse_atom()
            if not tag.positive or tag.negative:
                raise ExpressionError("'!' must be followed by a single tag")
            return Selection(frozenset(), frozenset(tag.positive))
        if tok in {"&", "|", ")"}:
            raise ExpressionError(f"unexpected {tok!r}")
        pos += 1
        return Selection(frozenset({tok}), frozenset())

    result = parse_expr()
    if pos != len(toks):
        raise ExpressionError(f"trailing input: {toks[pos:]!r}")
    return result


def closure(tags: Iterable[str], entails: Mapping[str, Mapping[str, float]] | None,
            threshold: float = 0.995) -> frozenset[str]:
    """Add every tag implied by the ones already present.

    `entails[a][b]` is P(b is in the set | a is in the set), estimated from the
    training data. A tag is added only when some present tag implies it at or
    above `threshold`; a low threshold does not "help", it invents tags.
    """
    have = set(tags)
    changed = True
    rules = entails or {}
    while changed:
        changed = False
        for tag in tuple(have):
            for dep, prob in rules.get(tag, {}).items():
                if prob >= threshold and dep not in have:
                    have.add(dep)
                    changed = True
    return frozenset(have)


@dataclass
class Compression:
    """One tag set, written as an expression, plus what it cost."""

    text: str
    base: frozenset[str]
    derived: frozenset[str]
    flat_tokens: int
    expr_tokens: int

    @property
    def savings(self) -> float:
        if self.flat_tokens == 0:
            return 0.0
        return 1.0 - self.expr_tokens / self.flat_tokens

    def as_dict(self) -> dict[str, object]:
        return {
            "text": self.text,
            "base": sorted(self.base),
            "derived": sorted(self.derived),
            "flat_tokens": self.flat_tokens,
            "expr_tokens": self.expr_tokens,
            "savings": round(self.savings, 4),
        }


def _tag_tokens(text: str) -> int:
    return sum(1 for tok in _tokens(text) if tok not in {"(", ")", "&", "|", "!"})


def token_count(text: str) -> int:
    """How many tags a written expression actually names."""
    return _tag_tokens(text)


def compress(
    tags: Iterable[str],
    entails: Mapping[str, Mapping[str, float]] | None = None,
    groups: Mapping[str, Sequence[str]] | None = None,
    threshold: float = 0.995,
) -> Compression:
    """Write a tag set as an expression, dropping what the rest implies.

    `groups` names sets of interchangeable tags — the slots a tagger fills from
    a closed vocabulary, e.g. `{"hair_length": ["long_hair", "short_hair",
    "medium_hair"]}`. When two or more members of a group are present they are
    rendered as `(a | b)`, which records that this was one decision with two
    acceptable answers.

    The result is reproducible: the same input always produces the same text,
    because both the drop order and the render order are sorted.
    """
    tags = {t.strip() for t in tags if t and t.strip()}
    flat = len(tags)
    rules = entails or {}

    # Drop a tag only when another *surviving* tag implies it, then verify and
    # put back anything the closure failed to reach. Without the verification
    # step a chain like a -> b -> c could drop a tag that nothing left implies.
    base = set(tags)
    for tag in sorted(tags):
        if tag not in base:
            continue
        rest = base - {tag}
        implied = any(rules.get(other, {}).get(tag, 0.0) >= threshold for other in rest)
        if implied:
            base.discard(tag)

    recovered = closure(base, rules, threshold) if rules else frozenset(base)
    missing = tags - set(recovered)
    if missing:
        base |= missing

    derived = frozenset(tags) - frozenset(base)

    grouped: dict[str, str] = {}
    for name, members in (groups or {}).items():
        present = [m for m in members if m in base]
        if len(present) >= 2:
            for member in present:
                grouped[member] = name

    parts: list[str] = [tag for tag in sorted(base) if tag not in grouped]
    for name in sorted({g for g in grouped.values()}):
        members = sorted(t for t, g in grouped.items() if g == name)
        parts.append("(" + " | ".join(members) + ")")

    text = " & ".join(parts)
    return Compression(
        text=text,
        base=frozenset(base),
        derived=derived,
        flat_tokens=flat,
        expr_tokens=len(parts),
    )
