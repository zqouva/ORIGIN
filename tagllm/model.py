"""The decoder. Small on purpose; the prior does the heavy lifting.

Shape of the thing:

    prompt ids ──embed──mean pool──┐
                                   ├─ prefix token ─┐
    tag ids ───────embed───pos─────┴────────────────┴─ N pre-norm blocks ─ tied
                                                                          head
                                                                           │
                                                                        logits
                                                                        + α·prior

Tied input/output embeddings (`logits = h @ embedding.weight.T`) because a tag
vocabulary is 8k-25k rows and a second matrix that size buys nothing.

The prior enters *after* the blocks, at the logits, and never touches the
weights. That is deliberate: it is a frozen table, so it cannot be forgotten
during fine-tuning, cannot be corrupted by a bad batch, and costs one add per
token instead of a layer of parameters.

Sizes, all of which fit a Kaggle T4 (16 GB) with room to spare:

    tiny    6 layers, 384 wide,  6 heads   ~14M params   ~2 min/epoch @ 200k
    small  10 layers, 512 wide,  8 heads   ~34M params
    base   12 layers, 768 wide, 12 heads   ~85M params

`--d-model 384 --n-layer 6` is the default because the bottleneck on a single
T4 is examples/sec, and the ablation says most of the win is in the prior, not
in capacity.
"""

from __future__ import annotations

import re
import zlib
from dataclasses import dataclass

import torch
import torch.nn as nn
import torch.nn.functional as F

__all__ = ["ModelConfig", "TagDecoder", "TagTokenizer", "hash_prompt"]

PAD, BOS, EOS, UNK = 0, 1, 2, 3


def hash_prompt(text: str, vocab: int = 8192, max_len: int = 96) -> list[int]:
    """A prompt as a bag of hashed word ids.

    No prompt tokenizer to train, ship or version: a word is `crc32` into the
    table, so an unseen word still lands somewhere plausible instead of on
    `<unk>`. Collisions cost a little accuracy and save a whole vocabulary
    file, which for a 14M-parameter model is the right trade. Ids start at 1
    because 0 is padding.
    """
    toks = re.findall(r"[a-z0-9']+", text.lower())
    ids = [1 + zlib.crc32(t.encode()) % (vocab - 1) for t in toks][:max_len]
    return ids or [0]


class TagTokenizer:
    """One token per tag. No BPE: Danbooru tags are already the units.

    Splitting `long_hair` into subwords would let the model say `hair` when it
    meant `long_hair`, which is a wrong answer that looks fluent. The tag is
    the atom.
    """

    def __init__(self, tags: list[str]) -> None:
        self.specials = ["<pad>", "<bos>", "<eos>", "<unk>"]
        self.tags = list(tags)
        self.stoi = {t: i + len(self.specials) for i, t in enumerate(self.tags)}
        self.itos = {i: t for t, i in self.stoi.items()}
        for i, s in enumerate(self.specials):
            self.itos[i] = s

    def __len__(self) -> int:
        return len(self.tags) + len(self.specials)

    def encode(self, tags: list[str], max_len: int = 64) -> list[int]:
        ids = [self.stoi[t] for t in tags if t in self.stoi][:max_len]
        return ids + [EOS]

    def decode(self, ids: list[int]) -> list[str]:
        """Ids back to tags. A leading `<bos>` is skipped, not treated as the end.

        Targets are stored as `<bos> tag tag ... <eos>`, so breaking on the
        first special decoded every gold set to the empty set. Only `<pad>` and
        `<eos>` end a sequence.
        """
        out: list[str] = []
        for i in ids:
            if i in (EOS, PAD):
                break
            if i == BOS:
                continue
            tag = self.itos.get(i)
            if tag and not tag.startswith("<") and tag not in out:
                out.append(tag)
        return out

    def save(self, path: str) -> None:
        import json
        with open(path, "w", encoding="utf-8") as fh:
            json.dump({"tags": self.tags}, fh)

    @classmethod
    def load(cls, path: str) -> "TagTokenizer":
        import json
        with open(path, "r", encoding="utf-8") as fh:
            return cls(json.load(fh)["tags"])


@dataclass
class ModelConfig:
    vocab_size: int = 16_384
    prompt_vocab: int = 8192
    d_model: int = 384
    n_layer: int = 6
    n_head: int = 6
    max_tags: int = 64
    max_prompt: int = 96
    dropout: float = 0.1
    alpha: float = 1.0

    def params(self) -> int:
        emb = self.vocab_size * self.d_model
        block = 4 * self.d_model * self.d_model + 2 * self.d_model
        return emb + self.d_model * 4 + self.n_layer * block


class _Block(nn.Module):
    def __init__(self, cfg: ModelConfig) -> None:
        super().__init__()
        d = cfg.d_model
        self.ln1 = nn.LayerNorm(d)
        self.attn = nn.MultiheadAttention(d, cfg.n_head, dropout=cfg.dropout, batch_first=True)
        self.ln2 = nn.LayerNorm(d)
        self.mlp = nn.Sequential(
            nn.Linear(d, 4 * d), nn.GELU(), nn.Linear(4 * d, d), nn.Dropout(cfg.dropout)
        )

    def forward(self, x: torch.Tensor, mask: torch.Tensor | None) -> torch.Tensor:
        h = self.ln1(x)
        a, _ = self.attn(h, h, h, attn_mask=mask, need_weights=False)
        x = x + a
        return x + self.mlp(self.ln2(x))


class TagDecoder(nn.Module):
    def __init__(self, cfg: ModelConfig) -> None:
        super().__init__()
        self.cfg = cfg
        self.tok = nn.Embedding(cfg.vocab_size, cfg.d_model, padding_idx=PAD)
        self.prompt = nn.Embedding(cfg.prompt_vocab, cfg.d_model, padding_idx=PAD)
        self.pos = nn.Embedding(cfg.max_tags + 2, cfg.d_model)
        self.prefix = nn.Linear(cfg.d_model, cfg.d_model)
        self.blocks = nn.ModuleList(_Block(cfg) for _ in range(cfg.n_layer))
        self.ln_f = nn.LayerNorm(cfg.d_model)
        self.drop = nn.Dropout(cfg.dropout)
        self.apply(self._init)

    @staticmethod
    def _init(module: nn.Module) -> None:
        if isinstance(module, nn.Linear):
            nn.init.normal_(module.weight, std=0.02)
            if module.bias is not None:
                nn.init.zeros_(module.bias)
        elif isinstance(module, nn.Embedding):
            nn.init.normal_(module.weight, std=0.02)

    def _mask(self, length: int, device: torch.device) -> torch.Tensor:
        return torch.triu(torch.full((length, length), float("-inf"), device=device), 1)

    def forward(self, prompt_ids: torch.Tensor, tag_ids: torch.Tensor,
                prior: torch.Tensor | None = None) -> torch.Tensor:
        """logits [B, L, V] for the tag positions, prior already added."""
        b, length = tag_ids.shape
        keep = (prompt_ids != PAD).unsqueeze(-1).to(self.prompt.weight.dtype)
        pooled = self.prompt(prompt_ids) * keep
        p = pooled.sum(dim=1) / keep.sum(dim=1).clamp(min=1.0)  # masked mean
        prefix = self.prefix(p).unsqueeze(1)                  # [B, 1, d]

        x = self.tok(tag_ids) + self.pos(torch.arange(length, device=tag_ids.device))
        x = self.drop(torch.cat([prefix, x], dim=1))          # [B, 1+L, d]

        mask = self._mask(length + 1, tag_ids.device)
        for block in self.blocks:
            x = block(x, mask)
        x = self.ln_f(x)[:, 1:]                               # drop the prefix row

        logits = x @ self.tok.weight.T
        if prior is not None:
            logits = logits + self.cfg.alpha * prior.unsqueeze(1)
        return logits
