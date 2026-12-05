"""Command line: build the data, run the ablation, train, evaluate.

    python -m tagllm.cli build  --jsonl posts.jsonl --out tagllm-data
    python -m tagllm.cli ablate --seeds 5 --steps 1600
    python -m tagllm.cli train  --data tagllm-data --steps 4000
    python -m tagllm.cli eval   --data tagllm-data --ckpt tagllm-ckpt

`build` is the only step that touches the corpus. It writes one npz plus a
tokenizer, a sparse prior table and a meta file; nothing downstream needs the
raw posts again.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import numpy as np

from . import corpus
from .graph import TagGraph

__all__ = ["main"]

PROMPT_LEN = 64
TAG_LEN = 64


def _load_posts(args) -> list[corpus.Post]:
    if args.jsonl:
        return list(corpus.read_jsonl(args.jsonl, limit=args.limit))
    if args.tags:
        return list(corpus.read_tag_lines(args.tags))
    return corpus.synthetic_posts(n=args.limit or 512)


def _pack(prompt_ids: list[int], tag_ids: list[int], prior_idx, prior_val, n: int):
    p = np.zeros((n, PROMPT_LEN), dtype=np.int16)
    t = np.zeros((n, TAG_LEN), dtype=np.int16)
    pi = np.zeros((n, len(prior_idx[0]) if prior_idx else 0), dtype=np.int16)
    pv = np.zeros((n, len(prior_val[0]) if prior_val else 0), dtype=np.float16)
    for i in range(n):
        p[i, : len(prompt_ids[i])] = prompt_ids[i][:PROMPT_LEN]
        t[i, : len(tag_ids[i])] = tag_ids[i][:TAG_LEN]
    if prior_idx:
        for i in range(n):
            pi[i] = np.asarray(prior_idx[i], dtype=np.int16)
            pv[i] = np.asarray(prior_val[i], dtype=np.float16)
    return p, t, pi, pv


# The tokenizer reserves 0-3 for <pad>/<bos>/<eos>/<unk> (see model.py), so a
# graph index i is token i + OFFSET. Prior vectors must live in token space or
# the weighting silently reads the wrong tag's prior.
OFFSET = 4


def _token_prior(graph, visible, n_tokens: int) -> np.ndarray:
    scores = np.full(n_tokens, -20.0, dtype=np.float64)
    scores[OFFSET: OFFSET + graph.size] = graph.prior(visible)
    return scores


def cmd_build(args) -> int:
    from .model import BOS, EOS, TagTokenizer, hash_prompt

    posts = _load_posts(args)
    if not posts:
        raise SystemExit("no posts read; check --jsonl / --tags")
    vocab = corpus.build_vocab(posts, min_count=args.min_count, max_size=args.max_vocab)
    docs = corpus.encode_documents(posts, vocab)
    if len(docs) < 100:
        print(f"warning: only {len(docs)} usable posts; the model will overfit")

    graph = TagGraph.fit(docs, vocab)
    tok = TagTokenizer(vocab)
    pairs = corpus.build_pairs(posts, reveal=args.reveal, seed=args.seed)

    prompts: list[list[int]] = []
    tags: list[list[int]] = []
    prior_idx: list[list[int]] = []
    prior_val: list[list[float]] = []
    for pair in pairs:
        prompts.append(hash_prompt(pair.prompt, vocab=args.prompt_vocab, max_len=PROMPT_LEN))
        ids = tok.encode(pair.tags, max_len=TAG_LEN - 2)
        tags.append([BOS] + ids)
        gold = [tok.stoi[t] for t in pair.tags if t in tok.stoi]
        scores = _token_prior(graph, graph.encode(pair.revealed), len(tok))
        keep = list(np.argsort(-scores)[: args.prior_k])
        seen = set(keep)
        for g in gold:
            if g not in seen:
                keep[-1] = g
                seen.add(g)
        prior_idx.append(keep)
        prior_val.append([float(scores[i]) for i in keep])

    n = len(pairs)
    cut = int(n * (1 - args.val_frac))
    train_p, train_t, train_pi, train_pv = _pack(
        prompts[:cut], tags[:cut], prior_idx[:cut], prior_val[:cut], cut)
    val_p, val_t, val_pi, val_pv = _pack(
        prompts[cut:], tags[cut:], prior_idx[cut:], prior_val[cut:], n - cut)

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    np.savez_compressed(
        out / "dataset.npz",
        train_prompt=train_p, train_tags=train_t,
        train_prior_idx=train_pi, train_prior_val=train_pv,
        val_prompt=val_p, val_tags=val_t, val_prior_idx=val_pi, val_prior_val=val_pv,
        vocab_size=np.array(len(tok)),
    )
    tok.save(str(out / "tokenizer.json"))
    graph.sparse(k=args.prior_k).save(str(out / "prior.npz"))
    with open(out / "meta.json", "w", encoding="utf-8") as fh:
        json.dump({
            "posts": len(posts), "pairs": n, "train": cut, "val": n - cut,
            "vocab": len(vocab), "reveal": args.reveal, "prior_k": args.prior_k,
            "mean_tags": round(float(np.mean([len(p.tags) for p in pairs])), 2),
            "prompt_example": pairs[0].prompt,
            "tag_example": pairs[0].tags[:12],
        }, fh, indent=2)
    print(f"built {out}/dataset.npz  vocab={len(vocab)}  train={cut}  val={n - cut}")
    print(f"example prompt: {pairs[0].prompt}")
    return 0


def cmd_ablate(args) -> int:
    from .ablation import main as ablate_main
    argv = ["--seeds", str(args.seeds), "--steps", str(args.steps)]
    if args.json:
        argv += ["--json", args.json]
    return ablate_main(argv)


def cmd_train(args) -> int:
    from .model import ModelConfig, TagTokenizer
    from .train import TrainConfig, train

    tok = TagTokenizer.load(str(Path(args.data) / "tokenizer.json"))
    with np.load(Path(args.data) / "dataset.npz", allow_pickle=False) as z:
        vocab_size = int(z["vocab_size"])
    mcfg = ModelConfig(vocab_size=vocab_size, d_model=args.d_model,
                       n_layer=args.n_layer, n_head=args.n_head, max_tags=TAG_LEN)
    cfg = TrainConfig(steps=args.steps, batch=args.batch, lr=args.lr,
                      alpha=args.alpha, weight_scale=args.weight_scale,
                      out=str(Path(args.out)), device=args.device,
                      save_every=args.save_every, eval_every=args.eval_every)
    result = train(Path(args.data) / "dataset.npz", cfg, model_cfg=mcfg,
                   tokenizer=tok, resume=args.resume)
    print(json.dumps(result))
    return 0


def cmd_eval(args) -> int:
    import torch

    from .evaluate import evaluate_pairs, generate
    from .model import BOS, ModelConfig, TagDecoder, TagTokenizer
    from .train import TagDataset, resolve_device

    device = resolve_device(args.device)
    tok = TagTokenizer.load(str(Path(args.data) / "tokenizer.json"))
    state = torch.load(Path(args.ckpt) / "state.pt", map_location=device)
    with open(Path(args.ckpt) / "config.json", "r", encoding="utf-8") as fh:
        mcfg = ModelConfig(**json.load(fh)["model"])
    model = TagDecoder(mcfg).to(device)
    model.load_state_dict(state["model"])
    model.eval()

    ds = TagDataset(Path(args.data) / "dataset.npz", "val")
    n = min(args.examples, len(ds))
    preds, pairs = [], []
    for i in range(n):
        prompt, tags, pidx, pval = ds[i]
        ids = torch.as_tensor(prompt[None], dtype=torch.long, device=device)
        prior = torch.zeros(1, ds.vocab_size, device=device)
        prior[0].scatter_(0, torch.as_tensor(pidx, dtype=torch.long, device=device),
                          torch.as_tensor(pval, dtype=torch.float32, device=device))
        out = generate(model, ids, prior, max_tags=TAG_LEN - 1, alpha=args.alpha)
        preds.append(tok.decode(out))
        pairs.append(type("P", (), {"tags": tok.decode(tags.tolist()), "revealed": []})())
    print(json.dumps(evaluate_pairs(preds, pairs), indent=2))
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(prog="tagllm", description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)

    b = sub.add_parser("build", help="posts -> train/val npz")
    b.add_argument("--jsonl", default="")
    b.add_argument("--tags", default="")
    b.add_argument("--out", default="tagllm-data")
    b.add_argument("--limit", type=int, default=0)
    b.add_argument("--min-count", dest="min_count", type=int, default=20)
    b.add_argument("--max-vocab", dest="max_vocab", type=int, default=16000)
    b.add_argument("--prompt-vocab", dest="prompt_vocab", type=int, default=8192)
    b.add_argument("--reveal", type=float, default=0.32)
    b.add_argument("--prior-k", dest="prior_k", type=int, default=128)
    b.add_argument("--val-frac", dest="val_frac", type=float, default=0.1)
    b.add_argument("--seed", type=int, default=0)
    b.set_defaults(func=cmd_build)

    a = sub.add_parser("ablate", help="CPU ablation for PRTD")
    a.add_argument("--seeds", type=int, default=5)
    a.add_argument("--steps", type=int, default=1600)
    a.add_argument("--json", default="")
    a.set_defaults(func=cmd_ablate)

    t = sub.add_parser("train", help="train the decoder")
    t.add_argument("--data", default="tagllm-data")
    t.add_argument("--out", default="tagllm-ckpt")
    t.add_argument("--steps", type=int, default=4000)
    t.add_argument("--batch", type=int, default=64)
    t.add_argument("--lr", type=float, default=3e-4)
    t.add_argument("--d-model", dest="d_model", type=int, default=384)
    t.add_argument("--n-layer", dest="n_layer", type=int, default=6)
    t.add_argument("--n-head", dest="n_head", type=int, default=6)
    t.add_argument("--alpha", type=float, default=1.0)
    t.add_argument("--weight-scale", dest="weight_scale", type=float, default=1.0)
    t.add_argument("--save-every", dest="save_every", type=int, default=500)
    t.add_argument("--eval-every", dest="eval_every", type=int, default=500)
    t.add_argument("--resume", default="")
    t.add_argument("--device", default="auto")
    t.set_defaults(func=cmd_train)

    e = sub.add_parser("eval", help="score a checkpoint by generation")
    e.add_argument("--data", default="tagllm-data")
    e.add_argument("--ckpt", default="tagllm-ckpt")
    e.add_argument("--examples", type=int, default=128)
    e.add_argument("--alpha", type=float, default=1.0)
    e.add_argument("--device", default="auto")
    e.set_defaults(func=cmd_eval)

    args = ap.parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
