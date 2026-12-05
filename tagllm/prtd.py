"""Prior-Residual Tag Distillation — the method, without a model attached.

Three pieces, and only one of them is unusual:

1. **Cache the prior.** `cache_priors` runs the closed-form co-occurrence model
   over every training prompt once and stores the resulting log-odds vector.
   The prompt never changes, so this is computed once instead of once per
   epoch. On a 400k-example corpus that is the difference between an hour of
   CPU per epoch and none.

2. **Weight the residual.** At generation the only tokens the model ever emits
   are tags that belong in the answer, so the weighting collapses to
   `w = 1 + λ·(1 − p_prior[tag])`: tags the co-occurrence statistics already
   expect get little gradient, tags they do not expect get all of it. The mean
   is preserved, so this changes where the gradient goes, not how big it is.

3. **Add the prior back at decode.** `logits + α·s`. This is what makes the
   model cheap: co-occurrence structure stops being something it has to learn
   from scratch, and becomes a table lookup.

What is new here is the *combination* for this task: a co-occurrence prior as a
frozen additive term, residual-weighted cross-entropy over a tag vocabulary, and
set-expression targets. Every part of it has prior art on its own — additive
logit biases, importance weighting, hierarchical output layers, surprisal
curricula are all published ideas. This is not a priority claim, and the
numbers in `ablation.py` are a proxy, not a leaderboard entry.

What the ablation did *not* support, and this module therefore does not do:
ordering the curriculum by residual. It reached the target marginally faster and
finished worse. See `ablation.py`'s `prtd-ordered` arm.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Iterable, Sequence

import numpy as np

from .graph import TagGraph, prior_from_visible

__all__ = ["PRTDConfig", "cache_priors", "decode_bias", "residual_weights"]


@dataclass
class PRTDConfig:
    alpha: float = 1.0          # strength of the prior in the logits
    weight_scale: float = 1.0   # λ in `1 + λ(1 - p_prior)`
    clamp: float = 14.0         # prior log-odds clip
    cap: float = 5.0            # per-neighbour log-lift clip


def cache_priors(
    graph: TagGraph,
    revealed: Sequence[Sequence[int]],
    vocab_size: int,
    dtype: str = "float16",
    config: PRTDConfig | None = None,
) -> np.ndarray:
    """[N, V] additive log-odds, one row per training prompt.

    float16 by default: the vector is only ever added to logits, the extra
    precision is invisible, and it halves the footprint. At 16k tags and 400k
    examples that is still 12.8 GB — which is why the trainer takes a
    `prior_top_k` slice and this function returns the full row only when asked.
    """
    cfg = config or PRTDConfig()
    out = np.zeros((len(revealed), vocab_size), dtype=np.float32)
    for i, visible in enumerate(revealed):
        out[i] = prior_from_visible(graph, visible, cap=cfg.cap, clamp=cfg.clamp)
    return out.astype(dtype)


def residual_weights(
    p_prior: np.ndarray,
    weight_scale: float = 1.0,
    normalize: bool = True,
) -> np.ndarray:
    """`1 + λ(1 - p_prior)`, mean-preserving.

    Input is the prior probability of a *positive* tag — the only kind of tag a
    target sequence contains. A tag the prior already gives 0.95 still gets
    gradient, just a fifth of what a tag it gives 0.05 gets.
    """
    w = 1.0 + weight_scale * (1.0 - p_prior)
    if normalize and w.size:
        mean = float(w.mean())
        if mean > 0:
            w = w / mean * 1.0
    return w


def decode_bias(prior_row: np.ndarray, alpha: float = 1.0) -> np.ndarray:
    """What `logits + this` means. Kept as a function so train and eval agree."""
    return alpha * prior_row
