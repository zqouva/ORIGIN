# G — Autonomous development specification

The requirement is that ORIGIN improves because it *discovers better
computational methods*, not because a developer periodically replaces its code.
This document specifies the loop, the evidence rules, and — first — the boundary
of what is actually possible with the current substrate.

---

## 0. The boundary, stated first

Three different things are often called "self-improvement". Only two are real
here.

| claim | possible? | why |
|---|---|---|
| **Parameter search** — find better numbers for an existing construction | **yes** | it is optimisation against a verifier; `refine()` already does a small version |
| **Program discovery** — find a composition of existing operators that fits a target better | **yes** | `induce()` does this for masks; the same search generalises to paint and rigs |
| **Operator invention** — add a *new kind* of local function | **partly** | possible inside a declared family grammar (radial, harmonic, flow-advection, convolution, spline); not possible outside it, because there is no representation for an unimagined operation |
| **Architecture invention** — change the representation itself | **no, not autonomously** | changing the representation invalidates every stored program and every verifier. A system can propose it; it cannot safely perform it without a human gate |

The brief says "do not assume the answer is yes". This is the answer: two and a
half of the four are achievable, and the document says which.

The honest statement of the ceiling: **the system can get better at using what it
has, and can extend its vocabulary within families it was given. It cannot
transcend the representation.** Any claim beyond that is marketing.

---

## 1. The loop

```
   ┌─────────────────────────────────────────────────────────────┐
   │ 1. DIAGNOSE   find the failure mode, not the bad frame       │
   │ 2. HYPOTHESISE propose a change with a predicted effect      │
   │ 3. EXPERIMENT generate the discriminating cases              │
   │ 4. EVALUATE   measure against the same verifier + holdout    │
   │ 5. ACCEPT     keep only if it beats the incumbent, net       │
   │ 6. RECORD     version, hash, evidence, rollback path         │
   │ 7. REVISIT    re-test accepted changes when the verifier     │
   │               or the corpus changes                          │
   └─────────────────────────────────────────────────────────────┘
```

Each stage has a data structure and an evidence rule. None of them is a language
model "thinking"; they are searches with recorded evidence.

### 1.1 Diagnose

A failure is a **predicate violation with a location**:

```
Diagnosis := { claim, predicate, measured, expected, sheets_involved,
               stage,          // compose | paint | grade | raster
               class }         // coverage | relation | count | attribute | grade
```

`stage` is what makes the diagnosis actionable. "The subject is too small" is a
composition failure (`shot`/`pan`); "the shadow is in the wrong place" is a light
failure (`key_angle`); "the line is too heavy" is a paint failure (`ink`).

The implemented seed: `refine()` computes `coverage`, `balance`, `contrast`,
`edge` and searches three composition knobs. That is stage 1 + 2 + 3 + 5 for one
failure class, in miniature.

### 1.2 Hypothesise

A hypothesis is a **typed edit with a predicted delta**:

```
Hypothesis := { edit,            // parameter Δ, or program replacement, or new operator
                predicts,        // which predicate should move, in which direction
                cost,            // nodes added, milliseconds added
                kills_if }       // the observation that would refute it
```

`kills_if` is mandatory. A hypothesis that cannot fail is not admitted. This is
the single most important rule in the document.

### 1.3 Experiment

The experiment is a **discriminating set**, not a random sample: prompts chosen
so that the hypothesis and its negation predict *different* measurements.

```
Experiment := { cases[],          // prompt × seed × size
                control,          // incumbent, same cases
                repeats }         // must be >1: determinism is a claim to verify
```

Because rendering is deterministic, `repeats` is cheap and any variance is a bug.

### 1.4 Evaluate

Two numbers, always together:

- **fit**: the verifier score on the experiment cases.
- **holdout**: the same verifier on a set the hypothesis was not allowed to see.

Acceptance requires `fit ↑` **and** `holdout` not ↓. This is the guard against
the failure mode that kills self-improving systems: a change that satisfies the
cases it was designed against and nothing else.

### 1.5 Accept, record, revisit

```
Record := { id, parent, diff, evidence{fit, holdout, cases, control},
            author,        // human | search | induction
            created, supersedes, status }
```

Every accepted record is a content-addressed revision. `supersedes` makes the
history a DAG, so a change can be reverted without losing what came after.
`revisit` re-runs accepted records when the verifier changes, because a verifier
change can retroactively invalidate a discovery.

---

## 2. Self-generated learning material

The system can build its own curriculum. The rule that keeps it honest:

> **Generated examples are hypotheses, not ground truth.**

Concretely:

| source | may be used as | may **not** be used as |
|---|---|---|
| engine render | a test case for *predicates the engine can already verify* (count, containment, coverage) | evidence that a composition is *good* |
| engine render vs. engine render | a consistency/determinism check | an aesthetic target |
| human-authored reference | ground truth for attributes it demonstrably has | a general style claim |
| external model output | a *comparison*, labelled external | ORIGIN's own capability |

A curriculum that only contains engine output teaches the engine to agree with
itself. That is why every loop above has a holdout drawn from prompts the
hypothesis did not see, and why `J-benchmark.md` insists on external baselines.

Legitimate self-generated curricula that *do* work:

1. **Parameter sweeps.** Vary one knob, measure the predicate, learn the response
   curve. This is system identification, and it is sound because the measurement
   is on rendered output, not on the hypothesis.
2. **Controlled variation.** Same rig, different pose → learn which joint ranges
   break containment. Sound for the same reason.
3. **Counterexample mining.** Find the prompt in the lexicon whose composition
   violates a predicate, then search the grammar for a fix. Sound because the
   violation is objective.
4. **Ablation.** Remove a sheet, measure the predicate delta → learn which sheets
   carry which claim. This is how `induce()` decides what to add.

## 3. Operator discovery (the real one)

The vocabulary grows by **residual decomposition**:

```
discover(target_region):
  1. fit the best program from the current vocabulary        (induce)
  2. residual R = target Δ fitted
  3. if ‖R‖ is below tolerance: stop, accept the program
  4. classify R's structure: radial? periodic? directional? edge-localised?
  5. propose the parametric family that matches that structure
  6. fit its parameters to R by coordinate descent
  7. accept only if  fit_gain > λ · complexity_added          (MDL rule)
  8. store as an Operator record with the evidence
```

Step 4 is a small classifier over residual statistics (radial symmetry,
autocorrelation period, orientation histogram, sparsity). Step 5 is a fixed
table of families. Step 7 is where honesty lives: `λ` is documented, and the
acceptance is logged.

**What this is not.** It cannot invent a family that is not in the table. It
cannot change the evaluation model (a node is still a local function of `p`). It
is SINDy-style sparse selection over a declared library, applied to 2D fields.
That is a real capability and a bounded one.

The implemented seed is `induce()`: greedy cover over ellipse/capsule primitives
with coordinate-descent polishing. On a two-disc target it reaches IoU 0.878 with
3 terms and 5 nodes. That is a *mask* induction, not an operator invention, and
the docs say so.

## 4. Relation to COU / RSA / EQM

Generation 0 supplies typed, total-or-failing operations and bounded composition
search (`aai.rs`). That is the right shape for a visual operator, and the wrong
granularity: `aai.rs` values are `Nat | Bool | Sym`, and a paint model is a
function over a plane.

The bridge, specified and not built:

```
Ty::Field                       a sampled scalar field over Ω
Ty::Colour                      linear RGB
Cou "smin"  : Field × Field × Nat → Field
Cou "ramp"  : Colour × Colour × Nat → Field → Colour
```

With those types, `Prog` (the existing tree) *is* the mask program, and RSA's
composition search *is* program search. That is the clean integration: do not
build a second search engine, extend the type system of the first.

RSA's recursive acquisition maps onto `discover()`: a residual is a sub-problem,
and a solved sub-problem becomes a reusable node. EQM's evidence accounting maps
onto `Record.evidence`: a node's support is the number of accepted cases it
improved, and it is *declined* when that support is zero — the same
"decline-when-unsupported" behaviour the quotient already has.

## 5. Auditability requirements

Every persistent change must satisfy all six:

| property | mechanism |
|---|---|
| reproducible | deterministic engine + recorded request + recorded version |
| versioned | content-addressed `Record.id`, parent pointers |
| evaluated | `evidence` is mandatory; a record without it is invalid |
| reversible | `supersedes` DAG; revert is a pointer move, not a rewrite |
| measurable | `fit` and `holdout` on a named slice |
| auditable | export as text; a human can read the diff of a program |

An autonomous change that fails any of these is not admitted, regardless of how
much it improves a score.

## 6. What the loop must never do

- Modify the verifier to make a change pass. The verifier is versioned and its
  changes are human-gated.
- Train on its own output and call the result evidence.
- Accept a change whose only support is the cases used to design it.
- Change the representation without a human gate.
- Delete a record it superseded. History is append-only.
