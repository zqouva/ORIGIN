"""Tag statistics, and the closed-form prior built from them.

Every number PRTD injects comes from here, and none of it needs a GPU: it is
counting. `fit` walks the training tag sets once and produces

  * the marginal P(tag), smoothed,
  * the pairwise conditional P(b | a), smoothed,
  * the entailment table `a -> {b: P(b|a)}` used by `algebra.compress`,
  * a per-document "residual" score that orders the curriculum.

The prior is a naive-Bayes log-odds: start at the marginal logit, add the
log-lift of each tag the prompt already reveals, damped by the square root of
how many were revealed. Summing undamped would let ten visible tags agree
themselves into certainty; the damping keeps a long prompt from saturating.

Memory. The pair table is V x V. At the ~9k tags a small model can afford that
is 320 MB in float32 and it is built once; above `dense_limit` `fit` refuses
rather than pretending. The production path in `train` only ever reads the
top-K neighbours of a tag, which is what `top_neighbours` returns.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Iterable, Mapping, Sequence

import numpy as np

__all__ = ["TagGraph", "prior_from_visible"]

EPS = 1e-9


@dataclass
class TagGraph:
    names: list[str]
    index: dict[str, int]
    count: np.ndarray          # [V] documents containing the tag
    pair: np.ndarray           # [V, V] P(b | a), smoothed
    total: int
    dense_limit: int = 8192

    # ---------------------------------------------------------------- basics --

    @property
    def size(self) -> int:
        return len(self.names)

    @property
    def marginal(self) -> np.ndarray:
        return (self.count + 1.0) / (self.total + 2.0)

    @property
    def base_logit(self) -> np.ndarray:
        p = self.marginal
        return np.log(p / (1.0 - p))

    def encode(self, tags: Iterable[str]) -> list[int]:
        return [self.index[t] for t in tags if t in self.index]

    # --------------------------------------------------------------- fitting --

    @classmethod
    def fit(
        cls,
        documents: Iterable[Sequence[int]],
        names: Sequence[str],
        alpha: float = 1.0,
        dense_limit: int = 8192,
    ) -> "TagGraph":
        """Count a corpus of tag-index sets.

        `documents` must already be encoded and free of duplicates within a
        document; `corpus.encode_documents` guarantees both.
        """
        size = len(names)
        if size > dense_limit:
            raise ValueError(
                f"{size} tags would need a {size}x{size} pair table "
                f"({size * size * 4 / 1e9:.1f} GB); densify only up to {dense_limit}. "
                "Use a smaller vocabulary or the top-K path."
            )
        count = np.zeros(size, dtype=np.float64)
        co = np.zeros((size, size), dtype=np.float64)
        index = {name: i for i, name in enumerate(names)}

        total = 0
        for doc in documents:
            if not doc:
                continue
            total += 1
            a = np.asarray(doc, dtype=np.int64)
            count[a] += 1
            # Indices are unique within a document, so plain fancy indexing
            # accumulates each pair exactly once.
            co[np.ix_(a, a)] += 1.0

        pair = (co + alpha) / (count[:, None] + alpha * size + EPS)
        return cls(names=list(names), index=index, count=count,
                   pair=pair.astype(np.float32), total=total,
                   dense_limit=dense_limit)

    # ------------------------------------------------------------ derivatives --

    def entailment(self, threshold: float = 0.9, top_k: int = 8) -> dict[str, dict[str, float]]:
        """`{a: {b: P(b|a)}}` for the dependencies strong enough to compress."""
        out: dict[str, dict[str, float]] = {}
        for a in range(self.size):
            row = self.pair[a]
            if row.max() < threshold:
                continue
            order = np.argsort(-row)[: top_k + 1]
            deps = {self.names[b]: float(row[b]) for b in order
                    if b != a and row[b] >= threshold}
            if deps:
                out[self.names[a]] = deps
        return out

    def top_neighbours(self, a: int, k: int = 32) -> tuple[np.ndarray, np.ndarray]:
        row = self.pair[a]
        order = np.argsort(-row)[: k + 1]
        order = order[order != a][:k]
        return order, row[order]

    def prior(self, visible: Sequence[int]) -> np.ndarray:
        return prior_from_visible(self, visible)

    def sparse(self, k: int = 64) -> "SparsePrior":
        """The part of the pair table a prior actually reads, at 1/k the size."""
        nbr_idx = np.zeros((self.size, k), dtype=np.int32)
        nbr_val = np.zeros((self.size, k), dtype=np.float16)
        for a in range(self.size):
            ids, vals = self.top_neighbours(a, k)
            nbr_idx[a, : len(ids)] = ids
            nbr_val[a, : len(vals)] = vals
        return SparsePrior(names=self.names, count=self.count, total=self.total,
                           nbr_idx=nbr_idx, nbr_val=nbr_val)

    def residual(self, documents: Iterable[Sequence[int]]) -> np.ndarray:
        """Per document: mean `1 - P(tag | the rest of the document)`.

        High means the co-occurrence statistics do not explain this document —
        it is a genuinely new combination, and it carries the most gradient per
        token. This is the curriculum key; nothing else uses it.
        """
        out: list[float] = []
        for doc in documents:
            if not doc:
                out.append(0.0)
                continue
            a = np.asarray(doc, dtype=np.int64)
            # Leave-one-out lift: P(tag | the other tags) minus P(tag) alone.
            support = self.pair[np.ix_(a, a)].sum(axis=0) - np.diagonal(self.pair[np.ix_(a, a)])
            predicted = np.minimum(1.0, support / max(1, len(a) - 1))
            out.append(float(np.mean(1.0 - predicted)))
        return np.asarray(out, dtype=np.float64)


@dataclass
class SparsePrior:
    """A TagGraph with only each tag's top-K neighbours kept.

    What gets shipped next to a checkpoint. At 16k tags and K=64 this is about
    6 MB, against 1 GB for the dense table, and the prior only ever reads one
    row per visible tag anyway — the dense matrix was never paying for itself
    after `fit`. Rows are padded with index 0 and logits that are never read,
    because `count` gates them below.
    """

    names: list[str]
    count: np.ndarray
    total: int
    nbr_idx: np.ndarray        # [V, K] int32
    nbr_val: np.ndarray        # [V, K] float16

    @property
    def size(self) -> int:
        return len(self.names)

    @property
    def index(self) -> dict[str, int]:
        return {n: i for i, n in enumerate(self.names)}

    @property
    def marginal(self) -> np.ndarray:
        return (self.count + 1.0) / (self.total + 2.0)

    @property
    def base_logit(self) -> np.ndarray:
        p = self.marginal
        return np.log(p / (1.0 - p))

    def prior(self, visible: Sequence[int], cap: float = 5.0, clamp: float = 14.0) -> np.ndarray:
        scores = self.base_logit.copy()
        rows = [v for v in visible if 0 <= v < self.size]
        if not rows:
            return np.clip(scores, -clamp, clamp)
        a = np.asarray(rows, dtype=np.int64)
        idx = self.nbr_idx[a]
        val = self.nbr_val[a].astype(np.float64)
        # Unused slots are zero, and must not contribute: index 0 is a real tag.
        valid = val > 0
        lift = np.log((val + EPS) / (self.marginal[idx] + EPS))
        lift = np.where(valid, np.clip(lift, -cap, cap), 0.0)
        scores = scores + np.zeros_like(scores)
        np.add.at(scores, idx.ravel(), lift.ravel())
        scores /= np.sqrt(len(rows))
        return np.clip(scores, -clamp, clamp)

    def save(self, path: str) -> None:
        np.savez_compressed(path, names=np.array(self.names), count=self.count,
                            total=np.array(self.total), nbr_idx=self.nbr_idx,
                            nbr_val=self.nbr_val)

    @classmethod
    def load(cls, path: str) -> "SparsePrior":
        z = np.load(path, allow_pickle=False)
        return cls(names=[str(n) for n in z["names"]], count=z["count"],
                   total=int(z["total"]), nbr_idx=z["nbr_idx"], nbr_val=z["nbr_val"])


def prior_from_visible(
    graph: TagGraph,
    visible: Sequence[int],
    cap: float = 5.0,
    clamp: float = 14.0,
) -> np.ndarray:
    """Additive log-odds over the whole vocabulary, given the tags already known.

    This is the `s` vector PRTD adds to the model's logits. It is a function of
    the prompt alone, so it can be computed once per example and cached — which
    is most of the wall-clock saving, since the model never has to spend steps
    rediscovering that `1girl` implies `solo`.
    """
    scores = graph.base_logit.copy()
    if not visible:
        return np.clip(scores, -clamp, clamp)
    a = np.asarray([v for v in visible if 0 <= v < graph.size], dtype=np.int64)
    if a.size == 0:
        return np.clip(scores, -clamp, clamp)
    lift = np.log((graph.pair[a] + EPS) / (graph.marginal + EPS))
    scores += np.clip(lift, -cap, cap).sum(axis=0) / np.sqrt(a.size)
    return np.clip(scores, -clamp, clamp)
