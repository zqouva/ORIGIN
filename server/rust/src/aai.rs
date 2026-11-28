//! ORIGIN AAI — the intelligence architecture.
//!
//! This module is the project proper. It contains no image code, no weights, no
//! network access and no probability model fitted by gradient descent. Every
//! capability here is a computation over symbols and small integers.
//!
//! Three layers, kept deliberately separate:
//!
//! * **Architecture** (this module): how capabilities are represented, acquired,
//!   validated, retained and composed.
//! * **Capabilities** (the COUs, the learned quotients, the discovered programs):
//!   what the architecture can currently do.
//! * **Applications** (`render`, `studio`, `community`, …): how people reach it.
//!
//! Generation 0 — constructive operation units, typed composition, bounded
//!   search, evidence-based acceptance, persistent memory.
//! Generation 1 — the Evidence-Quotient Mechanism: learn a finite-state
//!   quotient of observed histories instead of only composing given operations.
//! Generation 2 — discovery: construct procedures that were never supplied, and
//!   screen causal hypotheses by intervention rather than correlation.
//!
//! Nothing here is claimed to be general intelligence. Each piece is tested
//! against a held-out set, and failures are reported rather than smoothed over.

use std::collections::{BTreeMap, BTreeSet};

// ============================================================ layer 0: COUs ==

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Ty {
    Nat,
    Bool,
    Sym,
}

impl Ty {
    pub fn name(self) -> &'static str {
        match self {
            Ty::Nat => "nat",
            Ty::Bool => "bool",
            Ty::Sym => "sym",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Val {
    Nat(u64),
    Bool(bool),
    Sym(String),
}

impl Val {
    pub fn ty(&self) -> Ty {
        match self {
            Val::Nat(_) => Ty::Nat,
            Val::Bool(_) => Ty::Bool,
            Val::Sym(_) => Ty::Sym,
        }
    }
    pub fn nat(&self) -> Option<u64> {
        match self {
            Val::Nat(n) => Some(*n),
            _ => None,
        }
    }
    pub fn boolean(&self) -> Option<bool> {
        match self {
            Val::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn show(&self) -> String {
        match self {
            Val::Nat(n) => n.to_string(),
            Val::Bool(b) => b.to_string(),
            Val::Sym(s) => s.clone(),
        }
    }
}

/// A Constructive Operation Unit: a typed, total-or-explicitly-failing operation.
/// No hidden state, no allocation beyond its output, no side effects.
pub struct Cou {
    pub name: &'static str,
    pub args: &'static [Ty],
    pub out: Ty,
    pub cost: u32,
    pub run: fn(&[Val]) -> Option<Val>,
}

fn n(args: &[Val], i: usize) -> Option<u64> {
    args.get(i)?.nat()
}
fn b(args: &[Val], i: usize) -> Option<bool> {
    args.get(i)?.boolean()
}

/// The starting vocabulary. Small on purpose: the architecture's claim is that
/// useful procedures can be built from few, well-typed parts.
pub fn registry() -> Vec<Cou> {
    vec![
        Cou { name: "inc", args: &[Ty::Nat], out: Ty::Nat, cost: 1,
              run: |a| n(a, 0).map(|v| Val::Nat(v.wrapping_add(1))) },
        Cou { name: "double", args: &[Ty::Nat], out: Ty::Nat, cost: 1,
              run: |a| n(a, 0).map(|v| Val::Nat(v.wrapping_mul(2))) },
        Cou { name: "half", args: &[Ty::Nat], out: Ty::Nat, cost: 2,
              run: |a| n(a, 0).map(|v| Val::Nat(v / 2)) },
        Cou { name: "mod2", args: &[Ty::Nat], out: Ty::Nat, cost: 1,
              run: |a| n(a, 0).map(|v| Val::Nat(v % 2)) },
        Cou { name: "dec", args: &[Ty::Nat], out: Ty::Nat, cost: 1,
              run: |a| n(a, 0).map(|v| Val::Nat(v.saturating_sub(1))) },
        Cou { name: "not", args: &[Ty::Bool], out: Ty::Bool, cost: 1,
              run: |a| b(a, 0).map(|v| Val::Bool(!v)) },
        Cou { name: "is_even", args: &[Ty::Nat], out: Ty::Bool, cost: 2,
              run: |a| n(a, 0).map(|v| Val::Bool(v % 2 == 0)) },
        Cou { name: "gt3", args: &[Ty::Nat], out: Ty::Bool, cost: 1,
              run: |a| n(a, 0).map(|v| Val::Bool(v > 3)) },
        Cou { name: "add", args: &[Ty::Nat, Ty::Nat], out: Ty::Nat, cost: 1,
              run: |a| Some(Val::Nat(n(a, 0)?.wrapping_add(n(a, 1)?))) },
        Cou { name: "ite", args: &[Ty::Bool, Ty::Nat, Ty::Nat], out: Ty::Nat, cost: 1,
              run: |a| Some(Val::Nat(if b(a, 0)? { n(a, 1)? } else { n(a, 2)? })) },
    ]
}

// =================================================== layer 0: composition ====

/// A program is a typed tree over the vocabulary and the task's inputs.
#[derive(Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Prog {
    In(usize),
    App(usize, Vec<Prog>),
}

pub struct Program {
    pub tree: Prog,
    pub cost: u32,
    pub text: String,
}

fn eval(reg: &[Cou], p: &Prog, inputs: &[Val]) -> Option<Val> {
    match p {
        Prog::In(i) => inputs.get(*i).cloned(),
        Prog::App(op, kids) => {
            let cou = reg.get(*op)?;
            if kids.len() != cou.args.len() {
                return None;
            }
            let mut args = Vec::with_capacity(kids.len());
            for (k, want) in kids.iter().zip(cou.args.iter()) {
                let v = eval(reg, k, inputs)?;
                if v.ty() != *want {
                    return None; // typed composition: ill-typed nodes cannot run
                }
                args.push(v);
            }
            (cou.run)(&args)
        }
    }
}

fn render(reg: &[Cou], p: &Prog) -> String {
    match p {
        Prog::In(i) => format!("x{i}"),
        Prog::App(op, kids) => {
            let parts: Vec<String> = kids.iter().map(|k| render(reg, k)).collect();
            format!("{}({})", reg[*op].name, parts.join(", "))
        }
    }
}

fn cost_of(reg: &[Cou], p: &Prog) -> u32 {
    match p {
        Prog::In(_) => 0,
        Prog::App(op, kids) => reg[*op].cost + kids.iter().map(|k| cost_of(reg, k)).sum::<u32>(),
    }
}

pub struct Example {
    pub inputs: Vec<Val>,
    pub output: Val,
}

pub struct Acquisition {
    pub program: Option<Program>,
    /// How many candidates were type-checked and evaluated.
    pub candidates: usize,
    /// Examples the program reproduces exactly, out of all examples given.
    pub fits: usize,
    pub total: usize,
}

/// Recursive Structural Acquisition: build programs bottom-up by type, up to a
/// cost bound, and accept the cheapest that reproduces every example.
///
/// The search is bounded by construction: no unbounded recursion, no random
/// sampling, no floating point. A failed search returns no program and says how
/// many candidates it rejected, which is the evidence for the failure.
pub fn acquire(reg: &[Cou], examples: &[Example], in_types: &[Ty], out_type: Ty,
               cost_bound: u32) -> Acquisition {
    if examples.is_empty() {
        return Acquisition { program: None, candidates: 0, fits: 0, total: 0 };
    }
    // bottom-up: programs of increasing cost, grouped by output type
    let mut by_type: BTreeMap<Ty, Vec<(u32, Prog)>> = BTreeMap::new();
    for t in [Ty::Nat, Ty::Bool, Ty::Sym] {
        by_type.insert(t, Vec::new());
    }
    for (i, t) in in_types.iter().enumerate() {
        by_type.get_mut(t).unwrap().push((0, Prog::In(i)));
    }

    let mut accepted: Option<Program> = None;
    let mut candidates = 0usize;
    let mut best_cost = u32::MAX;

    // enough rounds to reach cost_bound through nested application
    for _round in 0..=cost_bound {
        let snapshot = by_type.clone();
        let mut added: Vec<(Ty, u32, Prog)> = Vec::new();
        for cou in reg.iter() {
            let mut args: Vec<Vec<(u32, Prog)>> = Vec::new();
            for t in cou.args.iter() {
                args.push(snapshot.get(t).cloned().unwrap_or_default());
            }
            // cartesian product of already-built arguments, bounded per level
            let mut idx = vec![0usize; args.len()];
            if args.iter().any(|a| a.is_empty()) {
                continue;
            }
            let mut produced = 0usize;
            'product: loop {
                let mut kids = Vec::with_capacity(args.len());
                let mut cost = cou.cost;
                for (k, a) in idx.iter().enumerate() {
                    let (c, p) = &args[k][*a];
                    cost += *c;
                    kids.push(p.clone());
                }
                if cost <= cost_bound {
                    let prog = Prog::App(
                        reg.iter().position(|r| std::ptr::eq(r, cou)).unwrap(),
                        kids,
                    );
                    candidates += 1;
                    let ok = examples.iter().all(|e| {
                        matches!(&eval(reg, &prog, &e.inputs), Some(v) if *v == e.output)
                    });
                    if ok && cou.out == out_type && cost < best_cost {
                        best_cost = cost;
                        accepted = Some(Program {
                            text: render(reg, &prog),
                            tree: prog.clone(),
                            cost,
                        });
                    }
                    added.push((cou.out, cost, prog));
                    produced += 1;
                }
                // advance the mixed-radix index
                let mut carry = true;
                for k in (0..idx.len()).rev() {
                    if !carry {
                        break;
                    }
                    idx[k] += 1;
                    if idx[k] >= args[k].len() {
                        idx[k] = 0;
                    } else {
                        carry = false;
                    }
                }
                if carry || produced > 4000 {
                    break 'product;
                }
            }
        }
        for (t, c, p) in added {
            let bucket = by_type.get_mut(&t).unwrap();
            bucket.push((c, p));
            bucket.sort_by(|a, b| a.0.cmp(&b.0));
            bucket.truncate(24); // bounded memory per type
        }
        if accepted.is_some() {
            break;
        }
    }

    let fits = match &accepted {
        Some(p) => examples
            .iter()
            .filter(|e| matches!(&eval(reg, &p.tree, &e.inputs), Some(v) if *v == e.output))
            .count(),
        None => 0,
    };
    Acquisition { program: accepted, candidates, fits, total: examples.len() }
}

pub fn run_program(reg: &[Cou], p: &Prog, inputs: &[Val]) -> Option<Val> {
    eval(reg, p, inputs)
}

// ============================================ layer 1: evidence quotient ====

/// One observed history: inputs consumed in order, outputs produced in order.
#[derive(Clone, Debug)]
pub struct Trace {
    pub inputs: Vec<u64>,
    pub outputs: Vec<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// input symbol -> (output symbol, count)
    pub edges: BTreeMap<u64, (u64, u32)>,
    /// transitions that disagreed during merging and were kept apart
    pub conflicts: u32,
    /// how many observations arrived in this state
    pub support: u32,
}

/// The learned quotient: the smallest set of states consistent with every
/// observation, where a state is a class of prefixes that produced the same
/// outputs for the same inputs.
#[derive(Clone, Debug, Default)]
pub struct Quotient {
    pub states: Vec<State>,
    /// input symbol -> next state
    pub delta: BTreeMap<(usize, u64), usize>,
    pub start: usize,
    pub observations: usize,
    pub merged_pairs: usize,
    /// Observations where the same prefix produced different outputs.
    pub conflicts: usize,
}

impl Quotient {
    /// Predict the next output for `input` after the prefix, or decline.
    /// Declining is a first-class result: an unobserved transition is not a
    /// guess, and the caller is told the state was unknown.
    pub fn predict(&self, prefix: &[u64], input: u64) -> Prediction {
        let mut s = self.start;
        for sym in prefix {
            match self.delta.get(&(s, *sym)) {
                Some(n) => s = *n,
                None => return Prediction::Unknown,
            }
        }
        match self.states.get(s).and_then(|st| st.edges.get(&input)) {
            Some((out, count)) => Prediction::Known { output: *out, evidence: *count, state: s },
            None => Prediction::Unknown,
        }
    }

    pub fn state_count(&self) -> usize {
        self.states.len()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Prediction {
    Known { output: u64, evidence: u32, state: usize },
    Unknown,
}

/// The Evidence-Quotient Mechanism.
///
/// Build a prefix tree acceptor over every observed history, then merge prefixes
/// whose evidence agrees on every input they share. Agreement is conservative:
/// two classes merge only if no input maps to two different outputs. Merging is
/// attempted in order of the evidence supporting the pair, which keeps the
/// larger-evidence structures intact.
///
/// This is a relative of RPNI-style state merging (Oncina & García, 1992) and is
/// not presented as a new algorithm; the contribution here is the evidence
/// accounting per state, which lets the system report how much support each
/// prediction has and decline when there is none.
pub fn learn_quotient(traces: &[Trace]) -> Quotient {
    // 1. prefix tree acceptor: one node per observed prefix
    let mut children: Vec<BTreeMap<u64, (u64, usize)>> = vec![BTreeMap::new()];
    let mut conflicts = 0usize;
    let mut observations = 0usize;
    for t in traces {
        let n = t.inputs.len().min(t.outputs.len());
        let mut cur = 0usize;
        for i in 0..n {
            let (inp, out) = (t.inputs[i], t.outputs[i]);
            observations += 1;
            cur = match children[cur].get(&inp).copied() {
                Some((o, child)) if o == out => child,
                Some(_) => {
                    // the same prefix produced two different outputs: the
                    // system is not deterministic. Count it, stop this trace.
                    conflicts += 1;
                    break;
                }
                None => {
                    let fresh = children.len();
                    children.push(BTreeMap::new());
                    children[cur].insert(inp, (out, fresh));
                    fresh
                }
            };
        }
    }

    let n_nodes = children.len();
    let mut support = vec![1u32; n_nodes];
    for c in children.iter() {
        for (_, child) in c.values() {
            support[*child] += 1;
        }
    }

    // 2. merge classes that never disagree about an observed input, taking the
    // best-supported pair first so strong evidence is not swallowed by noise
    let mut class: Vec<usize> = (0..n_nodes).collect();
    let mut merged_pairs = 0usize;
    loop {
        let mut reps: Vec<usize> = Vec::new();
        let mut seen = BTreeSet::new();
        for c in class.iter() {
            if seen.insert(*c) {
                reps.push(*c);
            }
        }
        let mut best: Option<(u32, usize, usize)> = None;
        for i in 0..reps.len() {
            for j in (i + 1)..reps.len() {
                let (a, b) = (reps[i], reps[j]);
                if disagree(&children, &class, a, b) {
                    continue;
                }
                let w = support[a].min(support[b]);
                if best.map(|(bw, _, _)| w > bw).unwrap_or(true) {
                    best = Some((w, a, b));
                }
            }
        }
        let Some((_, a, b)) = best else { break };
        for c in class.iter_mut() {
            if *c == b {
                *c = a;
            }
        }
        support[a] += support[b];
        merged_pairs += 1;
    }

    // 3. materialise states and transitions
    let mut index: BTreeMap<usize, usize> = BTreeMap::new();
    let mut states: Vec<State> = Vec::new();
    for c in class.iter() {
        if !index.contains_key(c) {
            index.insert(*c, states.len());
            states.push(State::default());
        }
    }
    let mut delta: BTreeMap<(usize, u64), usize> = BTreeMap::new();
    for (node, ch) in children.iter().enumerate() {
        let s = index[&class[node]];
        for (inp, (out, child)) in ch {
            let s2 = index[&class[*child]];
            let entry = states[s].edges.entry(*inp).or_insert((*out, 0));
            if entry.0 == *out {
                entry.1 += 1;
            } else {
                states[s].conflicts += 1;
            }
            states[s].support += 1;
            delta.entry((s, *inp)).or_insert(s2);
        }
    }

    let start = index[&class[0]];
    Quotient { states, delta, start, observations, merged_pairs, conflicts }
}

/// Every (input -> output) observation attached to the class.
fn class_edges(
    children: &[BTreeMap<u64, (u64, usize)>],
    class: &[usize],
    c: usize,
) -> BTreeMap<u64, u64> {
    let mut m = BTreeMap::new();
    for (i, node) in children.iter().enumerate() {
        if class[i] != c {
            continue;
        }
        for (inp, (out, _)) in node {
            m.entry(*inp).or_insert(*out);
        }
    }
    m
}

fn disagree(
    children: &[BTreeMap<u64, (u64, usize)>],
    class: &[usize],
    a: usize,
    b: usize,
) -> bool {
    let ea = class_edges(children, class, a);
    let eb = class_edges(children, class, b);
    ea.iter().any(|(i, o)| eb.get(i).map(|o2| o2 != o).unwrap_or(false))
}

// ================================================ layer 2: discovery (seed) ==

/// One variable's effect under intervention.
#[derive(Clone, Debug)]
pub struct Intervention {
    pub variable: usize,
    /// contexts tested (all other variables held fixed)
    pub contexts: u32,
    /// contexts in which changing this variable changed the output
    pub changes: u32,
}

impl Intervention {
    pub fn is_candidate(&self) -> bool {
        self.changes > 0
    }
    /// Fraction of tested contexts in which the variable mattered.
    pub fn strength(&self) -> f64 {
        if self.contexts == 0 {
            0.0
        } else {
            self.changes as f64 / self.contexts as f64
        }
    }
}

/// Interventional screening: hold every other variable fixed, vary this one, and
/// see whether the output moves. A variable that never moves the output under
/// intervention is not a cause of it in the tested contexts.
///
/// This is deliberately weak and deliberately honest: it is a screen over a
/// bounded context set, not a full causal model, and it reports how many
/// contexts it actually tested. Correlation is never used as evidence.
pub fn screen_causes<F: Fn(&[u64]) -> u64>(
    observe: F,
    n_vars: usize,
    domain: u64,
    max_contexts: u32,
) -> Vec<Intervention> {
    let mut out = Vec::new();
    if n_vars == 0 || domain < 2 {
        return out;
    }
    for i in 0..n_vars {
        let mut contexts = 0u32;
        let mut changes = 0u32;
        for ctx in 0..max_contexts as u64 {
            let mut assign = vec![0u64; n_vars];
            let mut c = ctx;
            for j in 0..n_vars {
                if j == i {
                    continue;
                }
                assign[j] = c % domain;
                c /= domain;
            }
            let mut first = None;
            let mut moved = false;
            for v in 0..domain {
                assign[i] = v;
                let y = observe(&assign);
                match first {
                    None => first = Some(y),
                    Some(f) if f != y => moved = true,
                    _ => {}
                }
            }
            contexts += 1;
            if moved {
                changes += 1;
            }
        }
        out.push(Intervention { variable: i, contexts, changes });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_composition_rejects_ill_typed_nodes() {
        let reg = registry();
        let inc = reg.iter().position(|c| c.name == "inc").unwrap();
        let not = reg.iter().position(|c| c.name == "not").unwrap();
        // not(inc(x)) builds fine as a tree but must not evaluate
        let bad = Prog::App(not, vec![Prog::App(inc, vec![Prog::In(0)])]);
        assert!(eval(&reg, &bad, &[Val::Nat(3)]).is_none());
        let good = Prog::App(not, vec![Prog::App(
            reg.iter().position(|c| c.name == "is_even").unwrap(),
            vec![Prog::In(0)],
        )]);
        assert_eq!(eval(&reg, &good, &[Val::Nat(3)]), Some(Val::Bool(true)));
    }

    #[test]
    fn acquisition_finds_a_two_unit_program_and_generalises() {
        let reg = registry();
        // target: n -> 2n + 1, built from double then inc
        let train: Vec<Example> = (0..6)
            .map(|n| Example { inputs: vec![Val::Nat(n)], output: Val::Nat(n * 2 + 1) })
            .collect();
        let a = acquire(&reg, &train, &[Ty::Nat], Ty::Nat, 4);
        let p = a.program.expect("should acquire a program");
        assert_eq!(a.fits, a.total);
        // held-out: values never seen during acquisition
        for n in [11u64, 42, 1000] {
            assert_eq!(
                run_program(&reg, &p.tree, &[Val::Nat(n)]),
                Some(Val::Nat(n * 2 + 1)),
                "held-out {n} via {}",
                p.text
            );
        }
        assert!(a.candidates > 0);
    }

    fn traces_of<F: Fn(u64) -> u64>(f: F, inputs: &[u64], len: usize) -> Vec<Trace> {
        inputs
            .iter()
            .map(|start| {
                let seq: Vec<u64> = (0..len).map(|i| (start + i as u64) % 6).collect();
                let outs: Vec<u64> = seq.iter().map(|v| f(*v)).collect();
                Trace { inputs: seq, outputs: outs }
            })
            .collect()
    }

    #[test]
    fn quotient_learns_a_rule_and_declines_when_unsupported() {
        // rule: output = 1 when input is even, else 0
        let t = traces_of(|v| if v % 2 == 0 { 1 } else { 0 }, &[0, 1, 2, 3, 4, 5], 8);
        let q = learn_quotient(&t);
        assert!(q.state_count() >= 1);
        for (inp, want) in [(0u64, 1u64), (1, 0), (2, 1), (3, 0), (4, 1), (5, 0)] {
            match q.predict(&[], inp) {
                Prediction::Known { output, .. } => assert_eq!(output, want, "input {inp}"),
                Prediction::Unknown => panic!("input {inp} should be known"),
            }
        }
        // a symbol never observed must be declined, not invented
        assert_eq!(q.predict(&[], 99), Prediction::Unknown);
    }

    #[test]
    fn quotient_separates_two_rules_from_the_same_prefix() {
        // same input, different output depending on history: a parity machine
        let t = vec![
            Trace { inputs: vec![1, 1, 1], outputs: vec![0, 1, 0] },
            Trace { inputs: vec![2, 2, 2], outputs: vec![0, 0, 0] },
        ];
        let q = learn_quotient(&t);
        // after one 1, a second 1 must give 1; after one 2, a second 2 gives 0
        match q.predict(&[1], 1) {
            Prediction::Known { output, .. } => assert_eq!(output, 1),
            other => panic!("unexpected {other:?}"),
        }
        match q.predict(&[2], 2) {
            Prediction::Known { output, .. } => assert_eq!(output, 0),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn retention_two_capabilities_coexist() {
        let reg = registry();
        let a = acquire(
            &reg,
            &(0..5).map(|n| Example { inputs: vec![Val::Nat(n)], output: Val::Nat(n + 1) }).collect::<Vec<_>>(),
            &[Ty::Nat],
            Ty::Nat,
            2,
        );
        let b = acquire(
            &reg,
            &(0..5).map(|n| Example { inputs: vec![Val::Nat(n)], output: Val::Nat(n * 2) }).collect::<Vec<_>>(),
            &[Ty::Nat],
            Ty::Nat,
            2,
        );
        let (pa, pb) = (a.program.unwrap(), b.program.unwrap());
        assert_eq!(run_program(&reg, &pa.tree, &[Val::Nat(7)]), Some(Val::Nat(8)));
        assert_eq!(run_program(&reg, &pb.tree, &[Val::Nat(7)]), Some(Val::Nat(14)));
    }

    #[test]
    fn quotient_generalises_to_longer_sequences() {
        // rule: output = input mod 3, learned from short traces only
        let t = traces_of(|v| v % 3, &[0, 1, 2, 3, 4, 5], 5);
        let q = learn_quotient(&t);
        let mut prefix: Vec<u64> = Vec::new();
        let (mut known, mut correct, mut total) = (0, 0, 0);
        for i in 0..30u64 {
            let inp = (i * 7 + 1) % 6;
            total += 1;
            if let Prediction::Known { output, .. } = q.predict(&prefix, inp) {
                known += 1;
                if output == inp % 3 {
                    correct += 1;
                }
            }
            prefix.push(inp);
        }
        assert!(known * 2 >= total, "too few supported predictions: {known}/{total}");
        assert_eq!(correct, known, "a supported prediction was wrong");
    }

    #[test]
    fn intervention_finds_the_real_cause_and_ignores_the_irrelevant_variable() {
        // y = (2*x1 + 3) mod 5; x0 and x2 have no effect
        let env = |a: &[u64]| (2 * a[1] + 3) % 5;
        let report = screen_causes(env, 3, 5, 16);
        assert!(!report[0].is_candidate(), "x0 is not a cause");
        assert!(report[1].is_candidate(), "x1 is the cause");
        assert_eq!(report[1].strength(), 1.0);
        assert!(!report[2].is_candidate(), "x2 is not a cause");
    }
}
