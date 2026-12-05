"""A small model whose only job is Danbooru tags.

`tagllm` turns a person's sentence into the tag set an anime model actually
understands. It is deliberately narrow: no world knowledge, no images, no
chat. One mapping, learned.

Modules:

  algebra      tag sets as boolean expressions (`a & (b | c) & !d`)
  graph        co-occurrence statistics, conditional odds, entailment
  corpus       Danbooru metadata -> (prompt, tag set) training pairs
  prtd         the training method: Prior-Residual Tag Distillation
  model        the decoder (needs torch)
  train        the training loop (needs torch)
  evaluate     tag-level F1, set F1, expression validity
  ablation     CPU-only controlled experiment for PRTD (numpy only)
  cli          `python -m tagllm.cli {build,ablate,train,eval}`

Anything that needs torch imports it lazily, so `ablate`, `graph`, `algebra`
and `corpus` run on a box with no torch and no GPU.
"""

__version__ = "0.1.0"
