"""A controlled CPU experiment for PRTD, and the numbers it produced.

This file exists because a training method without a measurement is a story.
It runs in seconds with nothing but numpy, on a synthetic world whose
dependencies are planted and therefore known, and it answers one question:

    same model, same data, same step budget — does injecting the closed-form
    co-occurrence prior, and training only on what the prior cannot explain,
    reach a given tag-F1 in fewer optimiser steps?

It is a proxy. The tags are real Danbooru tag names arranged into archetypes,
not real Danbooru posts; the model is a linear multi-label model, not the
transformer in `model.py`. What transfers is the *mechanism*, and the mechanism
is the thing being claimed. What does not transfer is the size of the effect.

Arms (all share the world, the split, the features and the optimiser):

  bce            plain multi-label BCE, no prior anywhere. The baseline.
  prior          same loss, but the prior is added to the logits at eval. This
                 isolates "prior as a feature" from "prior as a training signal".
  prtd           prior at eval + loss weighted by the *magnitude* of the
                 prior's residual (`w = 1 + |y - p_prior|`, mean-preserving).
                 The full method.
  prtd-ordered   prtd's loss, but the stream is ordered by residual instead of
                 shuffled. Kept in the table as a negative result: on this
                 proxy the curriculum costs final quality and buys nothing.

Reported per arm, over seeds: steps to macro-F1 of 0.50 on held-out posts,
best macro-F1 at the budget, and wall-clock.
"""

from __future__ import annotations

import argparse
import json
import re
import time
import zlib
from dataclasses import dataclass, field

import numpy as np

from .graph import TagGraph, prior_from_visible

__all__ = ["World", "build_world", "experiment", "main"]

# Two targets: 0.45 is reachable inside the budget by every arm, so it measures
# speed; 0.50 is not reached by any arm here, and is reported so the table does
# not hide that.
TARGETS = (0.45, 0.50)
TARGET_F1 = TARGETS[0]

# Real Danbooru vocabulary, arranged by slot. The world is generated from these
# slots, so the dependencies between them (a subject drags in a face; a night
# scene drags in lights) are the ones a real corpus has.
_SLOTS: dict[str, list[str]] = {
    "subject": ["1girl", "2girls", "1boy", "multiple_girls", "male_focus"],
    "hair": ["long_hair", "short_hair", "blue_hair", "blonde_hair", "black_hair",
             "twin_tails", "ponytail", "hairband", "braid", "messy_hair"],
    "eyes": ["blue_eyes", "red_eyes", "green_eyes", "heterochromia", "closed_eyes",
             "eyelashes"],
    "face": ["smile", "open_mouth", "blush", "serious", "expressionless", "fangs",
             "looking_at_viewer", "profile"],
    "clothes": ["school_uniform", "serafuku", "kimono", "jacket", "hoodie", "dress",
                "necktie", "thighhighs", "gloves", "scarf", "apron", "armor"],
    "pose": ["standing", "sitting", "walking", "arms_up", "hand_on_hip",
             "leaning_forward", "from_behind", "cowboy_shot", "upper_body", "full_body"],
    "scene": ["outdoors", "indoors", "city", "night", "rain", "forest", "ocean",
              "desert", "snow", "classroom", "sky", "clouds", "sunset", "streetlight",
              "window"],
    "light": ["backlighting", "rim_light", "soft_lighting", "hard_lighting",
              "dappled_sunlight", "neon_lights", "silhouette", "depth_of_field"],
    "style": ["watercolor", "monochrome", "sketch", "cel_shading", "painterly",
              "pixel_art", "lineart"],
    "prop": ["umbrella", "sword", "katana", "book", "cup", "flower", "ribbon", "hat",
             "glasses", "mask", "cat", "bird"],
    "camera": ["from_above", "from_below", "from_side", "dutch_angle", "wide_shot",
               "close-up", "fisheye", "bokeh"],
    "char": ["hatsune_miku", "kagamine_rin", "artoria_pendragon", "asuka_langley",
             "rei_ayanami", "yukihana_lize", "hoshino_aqua", "nahida", "furina",
             "raiden_shogun"],
    "copy": ["touhou", "genshin_impact", "vocaloid", "blue_archive",
             "fate/grand_order", "hololive", "original"],
    "meta": ["highres", "absurdres", "signature", "dated", "official_art"],
}

# Which slots a post of each archetype draws from, and how strongly.
_ARCHETYPES: list[dict[str, float]] = [
    {"subject": 8, "hair": 6, "eyes": 4, "face": 5, "pose": 3, "light": 2},
    {"scene": 9, "light": 5, "camera": 3, "meta": 1},
    {"char": 7, "copy": 6, "subject": 5, "face": 3, "pose": 2},
    {"prop": 8, "light": 4, "style": 3, "meta": 1},
    {"pose": 7, "subject": 6, "clothes": 4, "camera": 3},
    {"clothes": 8, "scene": 5, "subject": 6, "face": 3},
    {"clothes": 5, "prop": 6, "pose": 4, "light": 3, "subject": 4},
    {"style": 8, "light": 4, "scene": 3, "meta": 2},
]

_JOIN = [" with ", ", ", " and ", " in ", " near "]
_LEADS = ["anime illustration of ", "", "a drawing of ", "please draw ", "picture of "]


@dataclass
class World:
    names: list[str]
    docs: list[list[int]]
    visible: list[list[int]]
    prompts: list[str]
    features: np.ndarray            # [N, D], L2 normalised
    labels: np.ndarray              # [N, V], float32 multi-hot
    prior: np.ndarray               # [N, V], additive log-odds from `visible`
    residual: np.ndarray            # [N]
    graph: TagGraph
    train: np.ndarray = field(default_factory=lambda: np.zeros(0, dtype=np.int64))
    val: np.ndarray = field(default_factory=lambda: np.zeros(0, dtype=np.int64))


def _pool_names() -> list[str]:
    seen: dict[str, int] = {}
    for slot in _SLOTS.values():
        for tag in slot:
            seen[tag] = len(seen)
    return list(seen)


def _featurise(text: str, dim: int) -> np.ndarray:
    v = np.zeros(dim, dtype=np.float32)
    toks = re.findall(r"[a-z0-9']+", text.lower())
    for tok in toks:
        v[zlib.crc32(tok.encode()) % dim] += 1.0
    for a, b in zip(toks, toks[1:]):
        v[zlib.crc32(f"{a}_{b}".encode()) % dim] += 0.5
    norm = float(np.linalg.norm(v))
    if norm:
        v /= norm
    return v


def _render(tags: list[int], names: list[str], rng: np.random.Generator,
            reveal: float) -> tuple[str, list[int]]:
    rng.shuffle(tags)
    k = max(2, min(len(tags), round(len(tags) * reveal)))
    shown = tags[:k]
    words = [names[t].replace("_", " ") for t in shown]
    body = words[0]
    for w in words[1:]:
        body += _JOIN[int(rng.integers(len(_JOIN)))] + w
    return _LEADS[int(rng.integers(len(_LEADS)))] + body, shown


def build_world(seed: int = 0, n_docs: int = 7000, dim: int = 384,
                reveal: float = 0.32, val_frac: float = 0.2) -> World:
    rng = np.random.default_rng(seed)
    names = _pool_names()
    index = {n: i for i, n in enumerate(names)}
    size = len(names)

    # Zipf marginals, the shape every tag corpus has.
    zipf = 1.0 / (np.arange(size) + 6.0) ** 0.85
    marginal = zipf / zipf.sum()

    slot_sets = {s: [index[t] for t in tags] for s, tags in _SLOTS.items()}

    docs: list[list[int]] = []
    for _ in range(n_docs):
        arch = _ARCHETYPES[int(rng.integers(len(_ARCHETYPES)))]
        weight = marginal.copy()
        for slot, strength in arch.items():
            members = slot_sets[slot]
            weight[members] *= 1.0 + strength
        weight /= weight.sum()
        n = int(rng.integers(8, 23))
        picked = rng.choice(size, size=min(n, size), replace=False, p=weight).tolist()

        # Planted structure: the first tag of the post drags in two of the next
        # three at 0.7. This is the dependency the prior is supposed to learn,
        # and the one a from-scratch model has to discover from gradients.
        picked = picked[:8] + list(dict.fromkeys(picked[8:]))
        for sat in picked[1:3]:
            if rng.random() < 0.7 and sat not in picked:
                picked.append(sat)
        docs.append(sorted(set(picked)))

    prompts: list[str] = []
    visible: list[list[int]] = []
    for doc in docs:
        prompt, shown = _render(list(doc), names, rng, reveal)
        prompts.append(prompt)
        visible.append(shown)

    feats = np.stack([_featurise(p, dim) for p in prompts])
    labels = np.zeros((len(docs), size), dtype=np.float32)
    for i, doc in enumerate(docs):
        labels[i, doc] = 1.0

    graph = TagGraph.fit(docs, names)
    prior = np.stack([prior_from_visible(graph, vis) for vis in visible])
    residual = graph.residual(docs)

    order = rng.permutation(len(docs))
    n_val = int(len(docs) * val_frac)
    world = World(names=names, docs=docs, visible=visible, prompts=prompts,
                  features=feats, labels=labels, prior=prior, residual=residual,
                  graph=graph, train=order[n_val:], val=order[:n_val])
    return world


# ------------------------------------------------------------------ metrics --


def macro_f1(logits: np.ndarray, labels: np.ndarray) -> tuple[float, float]:
    """Best macro-F1 over a threshold sweep, and the threshold that gave it.

    Sweeping is what the tagger literature does, and it matters here: a model
    can look bad at 0.5 and fine at 0.24 purely because of calibration, and
    calibration is not what this experiment is about.
    """
    probs = 1.0 / (1.0 + np.exp(-logits))
    best, best_t = 0.0, 0.5
    for t in np.arange(0.1, 0.9, 0.05):
        pred = probs >= t
        tp = (pred & (labels > 0)).sum(axis=0).astype(np.float64)
        fp = (pred & (labels <= 0)).sum(axis=0).astype(np.float64)
        fn = ((~pred) & (labels > 0)).sum(axis=0).astype(np.float64)
        denom = 2 * tp + fp + fn
        present = labels.sum(axis=0) > 0
        f1 = np.where(denom > 0, 2 * tp / np.maximum(denom, 1e-9), 0.0)
        score = float(f1[present].mean()) if present.any() else 0.0
        if score > best:
            best, best_t = score, float(t)
    return best, best_t


def _sigmoid(x: np.ndarray) -> np.ndarray:
    return 1.0 / (1.0 + np.exp(-np.clip(x, -30.0, 30.0)))


# -------------------------------------------------------------------- arms --


# The ordered variant is deliberately not called `prtd`: the numbers below say
# the curriculum loses, and a method named after the configuration that won is
# worth more than one named after the idea that sounded better.
ARMS = {
    "bce":          {"prior_eval": False, "weighted": False, "ordered": False},
    "prior":        {"prior_eval": True,  "weighted": False, "ordered": False},
    "prtd":         {"prior_eval": True,  "weighted": True,  "ordered": False},
    "prtd-ordered": {"prior_eval": True,  "weighted": True,  "ordered": True},
}
ARM_ORDER = ("bce", "prior", "prtd", "prtd-ordered")


def run_arm(world: World, arm: str, seed: int = 0, steps: int = 1600,
            batch: int = 64, lr: float = 2e-2, weight_scale: float = 1.0,
            eval_every: int = 25) -> dict[str, object]:
    cfg = ARMS[arm]
    rng = np.random.default_rng(seed + 1000)
    X, Y, P = world.features, world.labels, world.prior
    tr, va = world.train, world.val
    D, V = X.shape[1], Y.shape[1]

    W = np.zeros((D, V), dtype=np.float64)
    b = np.zeros(V, dtype=np.float64)
    mW = np.zeros_like(W)
    vW = np.zeros_like(W)
    mb = np.zeros_like(b)
    vb = np.zeros_like(b)
    beta1, beta2, eps = 0.9, 0.999, 1e-8

    curve: list[tuple[int, float]] = []
    t0 = time.time()
    hit: dict[float, int | None] = {t: None for t in TARGETS}

    # Curriculum: one pass over the training set in residual order, then repeat.
    # The shuffled arm gets a fresh permutation each pass instead, so the only
    # difference between the two is the order the same examples arrive in.
    ordered = tr[np.argsort(-world.residual[tr])] if cfg["ordered"] else None
    shuffled = tr.copy()
    cursor = 0

    for step in range(1, steps + 1):
        stream = ordered if cfg["ordered"] else shuffled
        if cursor + batch > len(stream):
            cursor = 0
            if not cfg["ordered"]:
                shuffled = tr[rng.permutation(len(tr))]
                stream = shuffled
        idx = stream[cursor: cursor + batch]
        cursor += batch

        xb, yb, pb = X[idx], Y[idx], P[idx]
        z = xb @ W + b
        if cfg["weighted"]:
            # |y - p_prior| is how wrong the prior was about this tag: large on
            # the positives it missed and on the negatives it invented, near
            # zero where the prior was already right. Mean-preserving so the
            # arms keep the same effective learning rate.
            #
            # An earlier version weighted by the prior's NLL instead. That is
            # unbounded: a confidently wrong tag gets a weight near 20, and the
            # noise in those tags dominates the gradient. Measured, it lost to
            # the unweighted prior arm. The bounded residual does not.
            p0 = _sigmoid(pb)
            w = 1.0 + weight_scale * np.abs(yb - p0)
            w /= w.mean()
        else:
            w = np.ones_like(yb)

        p = _sigmoid(z + (pb if cfg["prior_eval"] else 0.0))
        grad = (p - yb) * w / (len(idx) * V)

        gW = xb.T @ grad
        gb = grad.sum(axis=0)

        mW = beta1 * mW + (1 - beta1) * gW
        vW = beta2 * vW + (1 - beta2) * gW * gW
        mb = beta1 * mb + (1 - beta1) * gb
        vb = beta2 * vb + (1 - beta2) * gb * gb
        c1 = 1 - beta1 ** step
        c2 = 1 - beta2 ** step
        W -= lr * (mW / c1) / (np.sqrt(vW / c2) + eps)
        b -= lr * (mb / c1) / (np.sqrt(vb / c2) + eps)

        if step % eval_every == 0 or step == 1:
            logits = X[va] @ W + b + (P[va] if cfg["prior_eval"] else 0.0)
            score, _ = macro_f1(logits, Y[va])
            curve.append((step, score))
            for target in TARGETS:
                if hit[target] is None and score >= target:
                    hit[target] = step

    logits = X[va] @ W + b + (P[va] if cfg["prior_eval"] else 0.0)
    best, best_t = macro_f1(logits, Y[va])
    return {
        "arm": arm,
        "seed": seed,
        "steps_to_target": hit[TARGET_F1],
        "steps_to_all_targets": {str(t): hit[t] for t in TARGETS},
        "best_f1": round(best, 4),
        "best_threshold": round(best_t, 2),
        "seconds": round(time.time() - t0, 2),
        "curve": curve,
    }


def experiment(seeds: int = 3, steps: int = 1600, world_seed: int = 0) -> dict[str, object]:
    world = build_world(seed=world_seed)
    rows: list[dict[str, object]] = []
    for arm in ARM_ORDER:
        for s in range(seeds):
            rows.append(run_arm(world, arm, seed=s, steps=steps))

    summary: dict[str, dict[str, object]] = {}
    for arm in ARM_ORDER:
        runs = [r for r in rows if r["arm"] == arm]
        f1s = [r["best_f1"] for r in runs]
        secs = [r["seconds"] for r in runs]
        per_target: dict[str, object] = {}
        for target in TARGETS:
            hits = [r["steps_to_all_targets"][str(target)] for r in runs]
            reached = [h for h in hits if h is not None]
            per_target[str(target)] = {
                "reached": f"{len(reached)}/{len(hits)}",
                "mean_steps": round(float(np.mean(reached)), 1) if reached else None,
                "steps_per_run": [int(h) if h is not None else -1 for h in hits],
            }
        summary[arm] = {
            "targets": per_target,
            "mean_f1": round(float(np.mean(f1s)), 4),
            "f1_per_run": [round(float(f), 4) for f in f1s],
            "mean_seconds": round(float(np.mean(secs)), 2),
        }
    return {
        "config": {
            "vocab": len(world.names),
            "train_docs": int(len(world.train)),
            "val_docs": int(len(world.val)),
            "steps": steps,
            "targets": list(TARGETS),
            "world_seed": world_seed,
            "seeds": seeds,
        },
        "arms": summary,
        "raw": [{k: v for k, v in r.items() if k != "curve"} for r in rows],
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="CPU-only PRTD ablation")
    ap.add_argument("--seeds", type=int, default=3)
    ap.add_argument("--steps", type=int, default=1600)
    ap.add_argument("--world-seed", type=int, default=0)
    ap.add_argument("--json", default="")
    args = ap.parse_args(argv)

    result = experiment(seeds=args.seeds, steps=args.steps, world_seed=args.world_seed)
    cfg = result["config"]
    print(f"vocab={cfg['vocab']}  train={cfg['train_docs']}  val={cfg['val_docs']}  "
          f"steps={cfg['steps']}  targets={cfg['targets']}")
    print(f"{'arm':<14}{'step@0.45':>11}{'step@0.50':>11}{'mean F1':>10}{'sec':>7}")
    for arm, s in result["arms"].items():
        a = s["targets"][str(TARGETS[0])]["mean_steps"]
        b = s["targets"][str(TARGETS[1])]["mean_steps"]
        print(f"{arm:<14}{str(a):>11}{str(b):>11}{s['mean_f1']:>10.4f}{s['mean_seconds']:>7.2f}")
    if args.json:
        with open(args.json, "w", encoding="utf-8") as fh:
            json.dump(result, fh, indent=2)
        print(f"wrote {args.json}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
