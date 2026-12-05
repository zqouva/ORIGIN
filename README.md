# ORIGIN

A reasoning substrate, rebuilt from generation 0.

The interface in `web/` is unchanged. Everything behind it was deleted and
reconstructed: there is no program synthesizer, no C++ core, no training
pipeline, and no pretrained weights in this repository.

```
web/                the interface (unchanged)
origin/             the substrate and the service
  src/l0/           term · check · eval · index · search · ledger · trace
  src/l1/           vocabulary: the behavioural quotient of what was observed
  src/l2/           knowledge: claims, each carrying its evidence
  src/l3/           reasoning: analogy · composition · abduction · refinement
  src/l4/           language: weighted tags, parsed not rewritten
  src/g/            grounding: an encoder fitted here; its output is an observation
  src/image/        decode, encode, resample, CIELAB, measurement
  src/render/       operators (stylize, expand) and composition (generate)
  src/net/          HTTP/1.1, threads, no async runtime
  src/state.rs      accounts, media, moderation; durable facts are ledger records
  src/service.rs    the routes the interface calls
  tests/            R1–R5, the gate for the substrate
```

## Run

```sh
cd origin
cargo test            # R1–R5
cargo run --release   # http://127.0.0.1:8080
```

`ORIGIN_PORT`, `ORIGIN_STATE` (default `./state`) and `ORIGIN_WEB` are read at
startup. The first account created on a fresh install is the owner.

## What the layers actually do

**L0 — substrate.** A typed term language with ten total primitives. `check`
rejects ill-typed terms and confines recursion to the guarded `Nat` fold;
`eval` is pure, deterministic, fuel-bounded and depth-bounded; `index` finds a
term only if it is structurally equal; `search` enumerates bottom-up and
quotients by observed behaviour; `ledger` is append-only, hash-chained and
torn-tail tolerant.

**L1 — vocabulary.** Given traces, inputs that no trace separates become one
state. That quotient is the first object the system discovers rather than is
given. An input that was never observed is declined, never guessed.

**L2 — knowledge.** A claim is a ledger record with a provenance: `asserted`,
`derived`, `observed(encoder)` or `published`. The types keep an encoder's
output from being laundered into a derivation.

**L3 — reasoning.** Analogy is a longest-common-subsequence over term shapes;
composition is function composition; abduction returns the smallest typed
program consistent with the evidence, or nothing; refinement keeps the smaller
of two behaviourally identical programs.

**L4 — language.** A weighted-tag grammar. It reports what it could not place
instead of silently dropping it, and it never rewrites the prompt.

**G — grounding.** A k-means encoder fitted on the frames this install has seen,
describing 8×8 patches. Its output is recorded as `Observed(encoder)`. There are
no pretrained weights and no path from an observation to an axiom.

## What generation 0 does not do

Stated plainly, because a system that overstates itself is worse than a small one:

* **No trained image model.** `/api/generate` composes frames with ORIGIN's own
  renderer — named shapes, named lights — and reports `engine: "renderer"`.
  `/api/stylize` and `/api/expand` are deterministic operators, measured against
  the source they were given.
* **Search is bounded.** `Nat -> Nat`, primitives only, no recursion inside the
  search space. Out of bound it declines (`program: null`) rather than returning
  a near miss.
* **Google sign-in is refused** (501). Verifying a Google credential needs
  Google's keys; this build performs no network verification, so accepting a
  token would be trust, not authentication.
* **Animation** is not implemented (501).
* **Trainer controls** read and write `state/train/{status,control}.json`. There
  is no training daemon in this repository; the panel reports what those files
  say.
* **`/api/animate`, `/api/aai/*`** keep their paths because the interface calls
  them. The machines behind `/api/aai/*` are L1 and L0 — see below.

## Migration from `aai`

`server/rust/src/aai.rs` and the seven `/api/aai/*` handlers are gone. No code
and no state were carried over; the routes survive because the interface calls
them, and this is what each one means now:

| route | was | is |
|---|---|---|
| `POST /api/aai/quotient` | quotient over hand-written traces | L1 behavioural quotient + discovered vocabulary |
| `POST /api/aai/acquire` | untyped 10-op program search | L0 typed enumeration with observational canonicalisation; declines out of bound |
| `POST /api/aai/remember` | record into a bespoke store | L2 claim/record in the hash-chained ledger |
| `GET /api/aai/library` | record listing | ledger listing with verification state and torn-tail report |
| `GET /api/aai/library/:id` | one record | one ledger record |
| `POST /api/aai/compact` | store compaction | appends a checkpoint; refuses to compact over a ledger that fails verification |
| `POST /api/aai/publish` | publish a style | `style` record, validated palette, attributed author |
| `GET /api/aai/export` | export | the ledger as NDJSON |
| `POST /api/aai/import` | import | append-only import with rejected-line count |

Old records are not migrated: the previous store's format was not evidence of
anything this substrate can check, so it is not imported. The pre-wipe tree is at
tag `origin/gen0-checkpoint-20261205`.

## Recoverability

Two tags hold the history before the reconstruction:

* `origin/pre-reconstruction-20261129` — before the plan
* `origin/gen0-checkpoint-20261205` — the full tree immediately before this wipe
