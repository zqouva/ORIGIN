//! L1 — the discovered-object vocabulary.
//!
//! L1 does not introduce new representations. It answers one question about
//! observations: *which of these symbols behave the same?* Two inputs are one
//! state if no trace separates them. That quotient is the first object the
//! system can be said to have discovered rather than been given.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::l0::trace::Trace;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Quotient {
    /// Number of behavioural equivalence classes.
    pub states: usize,
    /// Number of (input, output) observations consumed.
    pub observations: usize,
    /// Pairs of inputs that were merged into one class.
    pub merged_pairs: usize,
    /// Classes, each a sorted list of input symbols.
    pub classes: Vec<Vec<u64>>,
    /// Input → output for every input whose behaviour was unambiguous.
    pub map: BTreeMap<u64, u64>,
    /// Inputs seen with contradictory outputs. A quotient that hides these
    /// would be inventing determinism, so they are reported.
    pub conflicts: Vec<u64>,
    /// Class index for each known input.
    pub class_of: BTreeMap<u64, u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Prediction {
    pub known: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<u64>,
    pub evidence: u32,
    pub reason: String,
}

/// Partition inputs by the outputs they produced.
pub fn quotient(traces: &[Trace]) -> Quotient {
    let mut map: BTreeMap<u64, u64> = BTreeMap::new();
    let mut conflicts: Vec<u64> = Vec::new();
    let mut observations = 0usize;
    let mut seen: BTreeMap<u64, Vec<u64>> = BTreeMap::new();

    for t in traces {
        for (i, o) in t.pairs() {
            observations += 1;
            seen.entry(i).or_default().push(o);
            match map.get(&i) {
                Some(prev) if *prev != o => {
                    if !conflicts.contains(&i) {
                        conflicts.push(i);
                    }
                }
                Some(_) => {}
                None => {
                    map.insert(i, o);
                }
            }
        }
    }

    // A class is the set of inputs that agree on every trace where both appear.
    let keys: Vec<u64> = map.keys().copied().collect();
    let mut classes: Vec<Vec<u64>> = Vec::new();
    let mut class_of: BTreeMap<u64, u64> = BTreeMap::new();
    for &k in &keys {
        let mut placed = false;
        for (ci, class) in classes.iter().enumerate() {
            let agrees = class.iter().all(|other| {
                traces.iter().all(|t| {
                    let a = lookup(t, k);
                    let b = lookup(t, *other);
                    match (a, b) {
                        (Some(a), Some(b)) => a == b,
                        _ => true,
                    }
                })
            });
            if agrees {
                classes[ci].push(k);
                class_of.insert(k, ci as u64);
                placed = true;
                break;
            }
        }
        if !placed {
            classes.push(vec![k]);
            class_of.insert(k, (classes.len() - 1) as u64);
        }
    }

    let mut merged_pairs = 0usize;
    for c in &classes {
        if c.len() > 1 {
            merged_pairs += c.len() * (c.len() - 1) / 2;
        }
    }

    Quotient {
        states: classes.len(),
        observations,
        merged_pairs,
        classes,
        map,
        conflicts,
        class_of,
    }
}

fn lookup(t: &Trace, i: u64) -> Option<u64> {
    t.pairs().find(|(a, _)| *a == i).map(|(_, b)| b)
}

impl Quotient {
    /// Predict only from evidence. An input never observed is declined, however
    /// plausible the nearest class looks.
    pub fn predict(&self, input: u64) -> Prediction {
        if self.conflicts.contains(&input) {
            return Prediction {
                known: false,
                output: None,
                evidence: 0,
                reason: "observations disagree on this input".into(),
            };
        }
        match self.map.get(&input) {
            Some(o) => Prediction {
                known: true,
                output: Some(*o),
                evidence: 1,
                reason: "observed directly".into(),
            },
            None => Prediction {
                known: false,
                output: None,
                evidence: 0,
                reason: "no observation covers this input; declined".into(),
            },
        }
    }

    /// Class of an observed input, used by the vocabulary to name objects.
    pub fn class(&self, input: u64) -> Option<usize> {
        self.class_of.get(&input).map(|c| *c as usize)
    }
}

/// The vocabulary proper: named classes the system can reuse.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Vocabulary {
    pub objects: Vec<Object>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Object {
    pub name: String,
    pub class: usize,
    pub members: Vec<u64>,
    pub output: Option<u64>,
    /// `observed` when it came from traces, `derived` when it came from search.
    pub origin: String,
}

impl Vocabulary {
    pub fn from_quotient(q: &Quotient) -> Vocabulary {
        let objects = q
            .classes
            .iter()
            .enumerate()
            .map(|(ci, members)| {
                let output = members.iter().find_map(|m| q.map.get(m).copied());
                Object {
                    name: format!("state-{ci}"),
                    class: ci,
                    members: members.clone(),
                    output,
                    origin: "observed".into(),
                }
            })
            .collect();
        Vocabulary { objects }
    }

    pub fn len(&self) -> usize {
        self.objects.len()
    }

    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    pub fn get(&self, name: &str) -> Option<&Object> {
        self.objects.iter().find(|o| o.name == name)
    }
}
