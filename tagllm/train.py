"""The training loop, sized for one Kaggle GPU.

Everything here is chosen for a single 16 GB T4 and a session that can be
killed at any minute:

  * **Sparse priors on disk.** The npz carries, per example, the 64 tag
    candidates the prior cares about and their log-odds. A dense 400k x 16k
    float16 block would be 12.8 GB; this is 100 MB.
  * **Resume anywhere.** `save_every` writes the model, the optimiser, the step
    count and the config together. Kaggle kills a 12-hour session; the second
    run picks up at step N instead of zero.
  * **The prior never trains.** It is added to the logits in `forward`. No
    parameters, no optimiser state, nothing to check-point.
  * **Grad accumulation** so a bigger effective batch does not need more VRAM.

Run `python -m tagllm.cli train --data tagllm-data --steps 4000`.
"""

from __future__ import annotations

import json
import math
import os
import time
from dataclasses import asdict, dataclass
from pathlib import Path

import numpy as np

from .model import ModelConfig, TagDecoder, TagTokenizer

__all__ = ["TrainConfig", "TagDataset", "collate", "train", "resolve_device"]


def resolve_device(name: str = "auto"):
    import torch
    if name != "auto":
        return torch.device(name)
    if torch.cuda.is_available():
        return torch.device("cuda")
    if getattr(torch.backends, "mps", None) and torch.backends.mps.is_available():
        return torch.device("mps")
    return torch.device("cpu")


@dataclass
class TrainConfig:
    steps: int = 4000
    batch: int = 64
    accum: int = 1
    lr: float = 3e-4
    warmup: int = 200
    weight_decay: float = 0.01
    grad_clip: float = 1.0
    alpha: float = 1.0
    weight_scale: float = 1.0
    seed: int = 0
    out: str = "tagllm-ckpt"
    save_every: int = 500
    eval_every: int = 500
    eval_examples: int = 96
    device: str = "auto"
    log: str = "train-log.jsonl"


class TagDataset:
    """The npz produced by `tagllm.cli build`."""

    def __init__(self, path: str | Path, split: str = "train") -> None:
        z = np.load(path, allow_pickle=False)
        self.prompt = z[f"{split}_prompt"]
        self.tags = z[f"{split}_tags"]
        self.prior_idx = z[f"{split}_prior_idx"]
        self.prior_val = z[f"{split}_prior_val"]
        self.vocab_size = int(z["vocab_size"])

    def __len__(self) -> int:
        return int(self.prompt.shape[0])

    def __getitem__(self, i: int):
        return (self.prompt[i], self.tags[i], self.prior_idx[i], self.prior_val[i])


def collate(batch, vocab_size: int):
    import torch
    prompt, tags, pidx, pval = zip(*batch)
    prompt_t = torch.as_tensor(np.stack(prompt), dtype=torch.long)
    tags_t = torch.as_tensor(np.stack(tags), dtype=torch.long)
    prior = torch.zeros(len(batch), vocab_size, dtype=torch.float32)
    for row, (idx, val) in enumerate(zip(pidx, pval)):
        prior[row].scatter_(0, torch.as_tensor(idx, dtype=torch.long),
                            torch.as_tensor(val, dtype=torch.float32))
    return prompt_t, tags_t, prior


def _lr_at(step: int, cfg: TrainConfig) -> float:
    if step < cfg.warmup:
        return cfg.lr * (step + 1) / max(1, cfg.warmup)
    progress = (step - cfg.warmup) / max(1, cfg.steps - cfg.warmup)
    return cfg.lr * 0.5 * (1.0 + math.cos(math.pi * min(1.0, progress)))


def train(data_path: str | Path, cfg: TrainConfig, model_cfg: ModelConfig | None = None,
          tokenizer: TagTokenizer | None = None, resume: str | None = None) -> dict[str, object]:
    import torch
    import torch.nn.functional as F

    device = resolve_device(cfg.device)
    torch.manual_seed(cfg.seed)
    rng = np.random.default_rng(cfg.seed)
    ds = TagDataset(data_path, "train")
    vt = TagDataset(data_path, "val") if _has_split(data_path, "val") else None

    mcfg = model_cfg or ModelConfig(vocab_size=ds.vocab_size)
    model = TagDecoder(mcfg).to(device)
    opt = torch.optim.AdamW(model.parameters(), lr=cfg.lr, weight_decay=cfg.weight_decay,
                            betas=(0.9, 0.95))
    scaler = torch.cuda.amp.GradScaler(enabled=device.type == "cuda")
    start = 0

    out = Path(cfg.out)
    out.mkdir(parents=True, exist_ok=True)
    if resume and (Path(resume) / "state.pt").exists():
        state = torch.load(Path(resume) / "state.pt", map_location=device)
        model.load_state_dict(state["model"])
        opt.load_state_dict(state["opt"])
        start = int(state["step"])
        print(f"resumed at step {start}")

    order = rng.permutation(len(ds))
    cursor = 0
    log_path = out / cfg.log
    t0 = time.time()
    model.train()

    for step in range(start, cfg.steps):
        lr = _lr_at(step, cfg)
        for group in opt.param_groups:
            group["lr"] = lr

        batch = []
        while len(batch) < cfg.batch:
            if cursor >= len(order):
                order = rng.permutation(len(ds))
                cursor = 0
            batch.append(ds[int(order[cursor])])
            cursor += 1

        prompt, tags, prior = collate(batch, ds.vocab_size)
        prompt, tags, prior = prompt.to(device), tags.to(device), prior.to(device)
        inp, tgt = tags[:, :-1], tags[:, 1:]

        with torch.autocast(device_type=device.type, enabled=device.type == "cuda"):
            logits = model(prompt, inp, prior)
            ce = F.cross_entropy(logits.reshape(-1, ds.vocab_size), tgt.reshape(-1),
                                 reduction="none", ignore_index=0).view(tgt.shape)
            # Residual weighting, restricted to real target tokens. At generation
            # the model only ever emits tags that belong, so the ablation's
            # `1 + λ|y - p|` reduces to `1 + λ(1 - p_prior[tag])` here.
            p_prior = torch.sigmoid(prior.gather(1, tgt.clamp(min=0)))
            valid = (tgt != 0).float()
            w = (1.0 + cfg.weight_scale * (1.0 - p_prior)) * valid
            loss = (ce * w).sum() / w.sum().clamp(min=1.0)
            loss = loss / cfg.accum

        scaler.scale(loss).backward()
        if (step + 1) % cfg.accum == 0:
            scaler.unscale_(opt)
            torch.nn.utils.clip_grad_norm_(model.parameters(), cfg.grad_clip)
            scaler.step(opt)
            scaler.update()
            opt.zero_grad(set_to_none=True)

        if step % 50 == 0:
            row = {"step": step, "loss": round(float(loss) * cfg.accum, 4),
                   "lr": round(lr, 6), "elapsed": round(time.time() - t0, 1)}
            print(row)
            with open(log_path, "a", encoding="utf-8") as fh:
                fh.write(json.dumps(row) + "\n")

        if (step + 1) % cfg.save_every == 0 or step + 1 == cfg.steps:
            _save(out, model, opt, step + 1, mcfg, cfg)

        if vt is not None and cfg.eval_every and (step + 1) % cfg.eval_every == 0:
            metrics = quick_eval(model, vt, tokenizer, mcfg, device, cfg.eval_examples,
                                 alpha=cfg.alpha)
            print({"step": step + 1, **metrics})
            with open(log_path, "a", encoding="utf-8") as fh:
                fh.write(json.dumps({"step": step + 1, **metrics}) + "\n")
            model.train()

    _save(out, model, opt, cfg.steps, mcfg, cfg)
    return {"steps": cfg.steps, "seconds": round(time.time() - t0, 1), "out": str(out)}


def _has_split(path: str | Path, split: str) -> bool:
    with np.load(path, allow_pickle=False) as z:
        return f"{split}_prompt" in z


def _save(out: Path, model, opt, step: int, mcfg: ModelConfig, cfg: TrainConfig) -> None:
    import torch
    torch.save({"model": model.state_dict(), "opt": opt.state_dict(), "step": step}, out / "state.pt")
    with open(out / "config.json", "w", encoding="utf-8") as fh:
        json.dump({"model": asdict(mcfg), "train": asdict(cfg)}, fh, indent=2)


def quick_eval(model, ds: TagDataset, tokenizer: TagTokenizer | None, mcfg: ModelConfig,
               device, examples: int, alpha: float = 1.0) -> dict[str, float]:
    """Set-F1 on a slice of validation, by generation, not by teacher forcing.

    Teacher-forced loss flatters a tag model: every position gets the true
    prefix, so one bad tag never poisons the rest. Generation has no such help,
    and the number a user cares about is what comes out of the sampler.
    """
    import torch
    from .evaluate import generate, set_scores

    n = min(examples, len(ds))
    model.eval()
    f1s: list[float] = []
    with torch.no_grad():
        for i in range(n):
            prompt, tags, pidx, pval = ds[i]
            ids = torch.as_tensor(prompt[None], dtype=torch.long, device=device)
            prior = torch.zeros(1, ds.vocab_size, device=device)
            prior[0].scatter_(0, torch.as_tensor(pidx, dtype=torch.long, device=device),
                              torch.as_tensor(pval, dtype=torch.float32, device=device))
            out = generate(model, ids, prior, max_tags=mcfg.max_tags, alpha=alpha)
            pred = tokenizer.decode(out) if tokenizer else [str(int(t)) for t in out]
            gold = tokenizer.decode(tags.tolist()) if tokenizer else [str(int(t)) for t in tags if t]
            f1s.append(set_scores(pred, gold)["f1"])
    return {"val_set_f1": round(float(np.mean(f1s)), 4) if f1s else 0.0}
