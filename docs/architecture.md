# ORIGIN — architecture, generations, and what this repository actually contains

This document exists because the project was mis-described in its own documentation.
ORIGIN is a **post-neural computational intelligence architecture**. It is not an image
generator, a video generator, an animation suite or a chat product. Visual work is one
capability that such an architecture may develop; it is not the architecture.

## The three layers

Every decision in this repository is meant to sit in exactly one layer.

| Layer | What it is | Where it lives |
|---|---|---|
| **1. Architecture** | How capabilities are represented, acquired, validated, retained and composed. Learning, memory, search, evidence, discovery. | `server/rust/src/aai.rs` |
| **2. Capabilities** | What the architecture can currently do: the COU vocabulary, learned quotients, acquired programs, and — as one application project — visual construction. | `aai.rs` for the symbolic capabilities; `server/cpp/` for visual construction |
| **3. Applications** | The software people use: studio, renderer, community, composer. | `web/`, HTTP routes in `main.rs` |

The rule: **if an explanation of ORIGIN needs the word "image", the explanation is wrong.**
Deleting `server/cpp/gen2/` from this repository must leave a project that is
still recognisably ORIGIN. It does: it leaves the learning architecture, its tests, its
memory and its evaluation. (This was tested literally: the previous visual generator,
`origin_scene.cpp`, was deleted in the Generation 2 rewrite and nothing outside
`server/cpp/gen2/` had to change except the build's file list.)

## Generations (research milestones, not releases)

**Generation 0 — foundation.** Constructive Operation Units: typed, stateless operations
with explicit failure. Typed composition, so an ill-typed tree cannot run. Bounded search
over compositions. Evidence-based acceptance: a structure is kept only if it reproduces
every example. Persistent, reusable structures.

*Implemented in* `aai.rs`: `Cou`, `registry`, `Val`, `Ty`, `Prog`, `eval`.
*Evidence*: `typed_composition_rejects_ill_typed_nodes`,
`retention_two_capabilities_coexist`.

**Generation 1 — learning.** The Evidence-Quotient Mechanism: instead of only composing
supplied operations, learn a finite-state quotient of observed histories. Build a prefix
tree acceptor over the observations, then merge prefix classes that never disagree about
an observed input, best-supported pair first. Each state carries per-transition evidence,
so the system can say how much support a prediction has and **decline when there is none**.

*Implemented in* `aai.rs`: `Trace`, `Quotient`, `learn_quotient`, `predict`.
*Evidence*: `quotient_learns_a_rule_and_declines_when_unsupported`,
`quotient_separates_two_rules_from_the_same_prefix`,
`quotient_generalises_to_longer_sequences`.
*Prior art, stated honestly*: this is a relative of RPNI-style state merging
(Oncina & García, 1992). The evidence accounting and the decline-on-no-evidence behaviour
are this project's additions, not a new algorithm.

**Generation 2 — discovery (seeded, not complete).** Two pieces exist and are tested:
program construction (`acquire` — build procedures that were never supplied, cheapest
first, type-checked) and interventional cause screening (`screen_causes` — hold every
other variable fixed, vary one, see whether the output moves).
*Evidence*: `acquisition_finds_a_two_unit_program_and_generalises`,
`intervention_finds_the_real_cause_and_ignores_the_irrelevant_variable`.
**Not done**: the full experiment loop (propose → run → revise), autonomous hypothesis
generation, and self-modification under versioning and rollback. Do not read the seed as
the milestone.

**Generation 3 — general intelligence.** Not started. Nothing here claims it. A system
that learns quotients of short histories and composes ten operations is a research
substrate, not general intelligence.

> **Naming note.** These are the *architecture's* research milestones. The visual
> project has its own Generation 2 and Generation 3 (`docs/gen2/`), which are
> capability layers built on this architecture, not stages of it. When a document
> says "Generation 2" without qualification, check which list it means.

## What the visual project is

`server/cpp/gen2/` constructs images from descriptions as a stack of flat 2D sheets:
each sheet is a program over the canvas plane (a signed-distance mask and a paint
model), composited in paint order, with volume read off the sheet's own distance
field. It is deterministic, it contains no model and no learned parameter, and it is
**one capability project** — an application of the architecture's ability to
represent and construct, not its definition. It is allowed to be judged as an image
system, separately from ORIGIN's research claims. The dossier is
[`docs/gen2/`](gen2/00-index.md); the previous 3D raymarcher was removed.

The stylizer (`origin_core.cpp`) and the `.origin` style format are the same kind of
thing: capability work, useful and self-contained, not the architecture.

## Honest status

* Architecture: Gen 0 and Gen 1 implemented and tested; Gen 2 seeded; Gen 3 absent.
* Capabilities: symbolic (typed composition, acquisition, quotient prediction) and visual
  (stylization, `.origin` styles, constructive rendering, animation strips).
* Applications: studio UI, renderer, community/social layer, prompt composer.
* Missing: persistence of learned structures across restarts (the quotient and programs
  currently live for the life of a request), a real Gen-2 experiment loop, and any
  evaluation against an external baseline.

The last point matters: no claim of superiority over neural approaches is made anywhere,
because no matched comparison has been run.
