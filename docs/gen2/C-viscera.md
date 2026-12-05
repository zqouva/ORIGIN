# C — VISCERA: the recovered definition

## 0. What changed

The first version of this document reported that VISCERA had **no definition
anywhere in the repository** (case-insensitive search, 0 matches) and asked for
one. It has now been supplied directly by the architect, in the brief itself.
This document supersedes that missing-definition report and records the
definition, its relationship to Gen 2 and Gen 3, and the integration plan.

The previous report's caution still applies and is kept as an appendix: VISCERA
is not mentioned anywhere in the code or docs that existed before this brief.
Nothing was invented to fill the gap, and nothing was removed.

## 1. The definition, as given

> ORIGIN is a new computational foundation for **visual intelligence**, not an
> image-generation application. Visual work is one capability that such an
> architecture may develop; it is not the architecture. The objective is to
> discover and engineer a generation architecture that can produce high-quality
> 2D images, understand complex prompts, preserve identity, anatomy and
> composition, reproduce styles, edit precisely, animate, **develop new visual
> capabilities without conventional foundation-model pretraining**, **inspect its
> own failures and improve its own generation methods**, and **invent new visual
> operations, representations and algorithms**.
>
> The ultimate goal is not merely to generate an image. It is to create a system
> capable of discovering how to become better at creating images.

That is VISCERA. It is not a module, not a renderer, and not a checkpoint. It is
the **whole loop**: representation → construction → verification → discovery →
better representation. Every deliverable in this dossier is one organ of it.

The acronym is not given in the brief and none is invented here. The name is
treated as a proper noun for the architecture.

## 2. What kind of thing it is

| question from the brief | answer |
|---|---|
| subsystem, method, architecture, or research direction? | **architecture** — a research direction with an executable substrate underneath it |
| its intended purpose | to acquire visual capability by construction and verification rather than by large-scale pretraining |
| relationship to Generation 2 | Gen 2 is VISCERA's first working *gitza*: the representation and the construction loop instantiated for native 2D stills |
| relationship to Generation 3 | Gen 3 is VISCERA applied across time, edits, references and a production workflow; it must reuse Gen 2's organs, not replace them |
| internal representations | the sheet program (field + paint), the field algebra, the asset/operator records, the claim contract, the evidence records |
| relationship to image generation | image generation is one output of the loop; the loop is the thing |
| relationship to visual knowledge acquisition | acquisition *is* the discovery loop (`G`); every accepted operator or program is knowledge |
| overlap with proposed components | `D` is its representation, `E` its Gen 2 instantiation, `F` its Gen 3 instantiation, `G` its self-development organ, `I` its mathematics, `J` its evidence protocol |

## 3. The organs, and which exist

VISCERA is specified as five organs. Naming them makes it possible to say which
ones are built, which are specified, and which are missing — the only useful
form of a status report.

```
        ┌──────────────────────────────────────────────────────────┐
        │  V (Vision)      representation: stratified 2D fields    │  built
        │                 — sheet = mask program + paint model     │
        ├──────────────────────────────────────────────────────────┤
        │  I (Inference)   construction: prompt → contract → stack  │  part built
        │                 — grammar, rig, lexicon, composition     │
        ├──────────────────────────────────────────────────────────┤
        │  S (Supervision) verification: predicates on stack+frame │  seed
        │                 — coverage/balance/edge now; claims next │
        ├──────────────────────────────────────────────────────────┤
        │  C (Cognition)   discovery: diagnose→hypothesise→test→   │  seed
        │                 accept→record  (induce() is the seed)    │
        ├──────────────────────────────────────────────────────────┤
        │  E (Evolution)   persistence: records, hashes, rollback  │  missing
        │                 — the memory that makes C cumulative     │
        └──────────────────────────────────────────────────────────┘
                     A (the artifact: what you asked for)
                     R (the record: why it is right)
        ───────────   V.I.S.C.E.R.A. — it was in the brief all along  ──
```

The honest reading of that diagram:

- **V, I — built.** They produce images today (`server/cpp/gen2/`).
- **S — seed only.** Four global statistics. A claim-bearing verifier is
  specified (`D` §7) and not built. This is the bottleneck: without it, C cannot
  tell a better frame from a different one.
- **C — seed only.** `induce()` is one arm of it (mask fitting by IoU). The
  hypothesis/evidence/rollback machinery is specified in `G` and not built.
- **E — missing.** Nothing persists. There is no memory, so discovery cannot
  accumulate, which means the loop cannot yet be called continuous.

**The consequence, stated plainly:** VISCERA's *construction* organ works and its
*self-improvement* organ does not yet exist. That is why the images are what they
are. A self-improving system with no verifier improves at satisfying its
verifier, and a four-statistic verifier rewards exactly the flatness that is
visible in the output. The benchmark (`J`) and the verifier are therefore not
side work; they are the missing half of the architecture.

## 4. The central question, and the current answer

> Can an intelligence system construct, acquire, refine, and autonomously improve
> the computational mechanisms required for high-quality visual generation
> instead of depending on a massive pretrained neural generator?

The brief says not to assume yes. The answer after this work is split:

| clause | current evidence | verdict |
|---|---|---|
| **construct** | 31 invariants; deterministic frames from a description; resolution-independent | **yes**, demonstrated |
| **acquire** | induction recovers an unseen region at IoU 0.878 from the vocabulary | **yes, narrowly**, in one family |
| **refine** | 13-step verification-guided search improves a measured contract | **yes, weakly** — the verifier is the limit |
| **autonomously improve the mechanisms** | the discovery loop is specified, not built; nothing persists | **not demonstrated** |
| **high quality** | the output is clean vector construction, flat and stereotyped (see `J` §1) | **no** |

So: VISCERA can construct and can acquire inside a declared grammar. It has not
yet earned the claim that it can become better at creating images by itself, and
it has not earned the claim of high quality. Both are falsifiable, and `J` is
written to falsify them.

## 5. Integration plan

VISCERA needs no new module. It needs the four missing organs finished, in the
order the diagnosis above gives:

**Stage 1 — S organ (verifier).** Claim-bearing contract with predicates
(`D` §7). This is the prerequisite for everything else: C without S is
fitness-free search, and E without S stores unverified junk.

**Stage 2 — E organ (persistence).** Records for operators, programs, rigs and
styles; content hashes; evidence; export/diff/rollback (`G` §1.5). Without E,
every discovery dies with the process and C can never compound.

**Stage 3 — C organ (discovery).** The full loop with `kills_if`, holdout, and
MDL acceptance (`G` §1, §3). The seed (`induce`) is already there.

**Stage 4 — S organ, second pass.** With programs accumulating, the verifier
must be re-tested: a system with more operators can satisfy a weak verifier more
cheaply, which is the classic collapse. `G` §0's fourth row (architecture
invention) stays human-gated.

Each stage ends at a gate that can fail (`K`). None of them edits `aai.rs` except
stage 5 of that roadmap, which adds `Ty::Field` / `Ty::Colour` and lets RSA
compose visual programs with the *existing* type system.

## 6. Why VISCERA and ORIGAMI are not rivals

- **ORIGAMI** is the *representation*: how a frame is written down (a stack of
  field programs). It is one answer to the question "what is an image".
- **VISCERA** is the *system*: how capability in a medium is acquired, checked,
  kept and extended. It is the answer to "what is visual intelligence".

ORIGAMI could be replaced — a different field family, a different composition
grammar — and VISCERA would be unchanged, because VISCERA's organs are
representation-agnostic. That is the test of whether the architecture is real:
swap the organ, keep the organism.

## 7. Relationship to COUs, RSA and EQM

VISCERA is the visual instantiation of the same three ideas already in
`server/rust/src/aai.rs`:

| ORIGIN (Gen 0/1) | VISCERA's visual counterpart | status |
|---|---|---|
| COU: typed, total-or-failing operation | a field operator (`smin`, `warp`, `ramp`, `cel`) | built (`gen2.h`) |
| Typed composition | mask/paint program trees | built |
| RSA: construct procedures never supplied | `induce()` / `discover()` over field programs | seed / spec |
| EQM: learn a quotient, carry evidence, **decline when unsupported** | records carry evidence; an unverified claim is reported, never dropped | spec (the reporting half is built) |
| Held-out verification | `fit` vs `holdout` on every accepted change | spec |

The one piece of EQM that matters most here is the *decline*. The engine already
declines in the small: an unknown token renders a generic composition and the
client reports the token as unplaced. VISCERA's discipline is to keep declining
at every level — no claim without a predicate, no operator without evidence, no
"better" without a held-out measurement.

## Appendix — the original missing-definition report (superseded)

Kept because it records what was and was not in the repository before this
brief:

> A case-insensitive search for `viscera` across every tracked file — Rust, C++,
> Python, JavaScript, HTML, CSS, Markdown, JSON, the Kaggle notebook and the docs
> tree — returned **0 matches**. No prior design note, stub module, API route,
> schema field or comment existed. The brief's instruction not to invent a
> definition was followed: nothing was invented and nothing was removed. Any one
> of these would have unblocked a prose definition: what it is for, its
> boundary, and its relationship to pixels.

That search result is still true. VISCERA is now defined by the architect's
brief, not by anything in the tree — which is why this document quotes the
brief rather than citing a source file.
