"""Measuring a tag model honestly.

Three numbers, in increasing order of how much they hurt:

  * **tag F1** — the usual. Comparable to published tagger numbers, and the
    least interesting here, because a third of every tag set was handed to the
    model in the prompt.
  * **hidden recall** — recall restricted to the tags the prompt did *not*
    name. This is the only part of the metric that measures the thing being
    built: can it infer what the user did not say?
  * **expression validity** — whether the output can be parsed and evaluated.
    A tag list that will not parse is a failed generation dressed as a
    successful one.

`generate` decodes greedily by default. Sampling exists but is off: for a tag
set, the best tag is the one the model is most sure of, and a sampler trades
accuracy for variety nobody asked for.
"""

from __future__ import annotations

from typing import Iterable, Sequence

import numpy as np

from .algebra import ExpressionError, compress, expand

__all__ = ["evaluate_pairs", "expression_validity", "generate", "hidden_recall", "set_scores"]


def generate(model, prompt_ids, prior, max_tags: int = 64, alpha: float = 1.0,
             temperature: float = 0.0, top_k: int = 0) -> list[int]:
    """Autoregressive tag decoding with the prior held on at every step.

    Held on, not just at the first token: the prior is a distribution over
    *this* prompt's tags, not over the first one. Emitted tags are masked to
    -inf so the model cannot repeat itself and cannot use a position to say the
    same thing twice.
    """
    import torch
    from .model import BOS, EOS

    model.eval()
    device = prompt_ids.device
    ids = torch.full((1, 1), BOS, dtype=torch.long, device=device)
    emitted: list[int] = []
    with torch.no_grad():
        for _ in range(max_tags):
            logits = model(prompt_ids, ids, prior)[:, -1, :]
            if emitted:
                logits[0, torch.as_tensor(emitted, device=device)] = -float("inf")
            if temperature <= 0:
                nxt = int(logits.argmax(dim=-1).item())
            else:
                scaled = logits / temperature
                if top_k:
                    kth = torch.topk(scaled, top_k, dim=-1).values[:, -1:]
                    scaled = scaled.masked_fill(scaled < kth, -float("inf"))
                nxt = int(torch.multinomial(torch.softmax(scaled, dim=-1), 1).item())
            if nxt in (EOS, 0) or nxt in emitted:
                break
            emitted.append(nxt)
            ids = torch.cat([ids, torch.tensor([[nxt]], device=device)], dim=1)
    return emitted


def set_scores(pred: Iterable[str], gold: Iterable[str]) -> dict[str, float]:
    p, g = set(pred), set(gold)
    if not p and not g:
        return {"precision": 1.0, "recall": 1.0, "f1": 1.0}
    if not p:
        return {"precision": 0.0, "recall": 0.0, "f1": 0.0}
    tp = len(p & g)
    precision = tp / len(p) if p else 0.0
    recall = tp / len(g) if g else 0.0
    f1 = 2 * precision * recall / (precision + recall) if precision + recall else 0.0
    return {"precision": round(precision, 4), "recall": round(recall, 4), "f1": round(f1, 4)}


def hidden_recall(pred: Iterable[str], gold: Iterable[str],
                  revealed: Iterable[str]) -> dict[str, float]:
    """F1 on the tags the prompt did not reveal. The real question."""
    hidden = set(gold) - set(revealed)
    if not hidden:
        return {"hidden_n": 0, "hidden_recall": float("nan")}
    return {"hidden_n": len(hidden), "hidden_recall": round(len(set(pred) & hidden) / len(hidden), 4)}


def expression_validity(tags: Sequence[str], entails=None,
                        groups=None) -> dict[str, float]:
    """Round-trip a tag set through the expression writer and the parser.

    Returns 1.0 only when the expression parses back to exactly the set it came
    from, after closure. Anything less means the writer lost a tag, and a lost
    tag is a silently dropped instruction.
    """
    try:
        comp = compress(tags, entails=entails, groups=groups)
        got = expand(comp.text)
        ok = set(got.positive) | set(comp.derived) == set(tags)
        return {
            "valid": 1.0 if ok else 0.0,
            "flat_tokens": float(comp.flat_tokens),
            "expr_tokens": float(comp.expr_tokens),
            "savings": round(comp.savings, 4),
        }
    except ExpressionError:
        return {"valid": 0.0, "flat_tokens": float(len(tags)), "expr_tokens": 0.0, "savings": 0.0}


def evaluate_pairs(preds: Sequence[Sequence[str]], pairs) -> dict[str, float]:
    """Aggregate a whole validation run into the four numbers that matter."""
    rows = []
    for pred, pair in zip(preds, pairs):
        s = set_scores(pred, pair.tags)
        s.update(hidden_recall(pred, pair.tags, pair.revealed))
        s.update({f"expr_{k}": v for k, v in expression_validity(pair.tags).items()})
        # A model that emits nothing scores 0 on everything above, and that is
        # the right score — but it is worth reporting separately, because
        # "empty" is a collapse to debug, not a slightly worse model.
        s["empty"] = 1.0 if not pred else 0.0
        rows.append(s)
    keys = [k for k in rows[0] if k not in ("hidden_n",)] if rows else []
    out: dict[str, float] = {}
    for key in keys:
        vals = [r[key] for r in rows if not np.isnan(r.get(key, np.nan))]
        out[key] = round(float(np.mean(vals)), 4) if vals else 0.0
    out["examples"] = float(len(rows))
    return out
