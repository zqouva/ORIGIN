//! L0.4 — the structural index.
//!
//! An index is not a cache: it is the substrate's answer to "have I seen this
//! object before, and what did it do?". Two entries collide only if they are
//! structurally equal or observationally indistinguishable, which is what makes
//! the quotient in `search` sound.

use std::collections::HashMap;

use crate::l0::term::Term;

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: u32,
    pub term: Term,
    pub digest: u64,
    pub behaviour: Option<Vec<u64>>,
    pub label: String,
    pub uses: u32,
}

#[derive(Default)]
pub struct Index {
    entries: Vec<Entry>,
    by_digest: HashMap<u64, Vec<u32>>,
    by_behaviour: HashMap<u64, Vec<u32>>,
    interned: u64,
}

/// Hash of an observed behaviour vector.
pub fn behaviour_key(b: &[u64]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in b {
        for byte in v.to_le_bytes() {
            h ^= byte as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

impl Index {
    pub fn new() -> Self {
        Self::default()
    }

    /// Intern a term: returns its id and whether it was newly added.
    pub fn intern(&mut self, term: Term) -> (u32, bool) {
        self.interned += 1;
        let digest = term.digest();
        if let Some(ids) = self.by_digest.get(&digest) {
            for id in ids {
                if self.entries[*id as usize].term == term {
                    return (*id, false);
                }
            }
        }
        let id = self.entries.len() as u32;
        self.entries.push(Entry {
            id,
            digest,
            term,
            behaviour: None,
            label: String::new(),
            uses: 0,
        });
        self.by_digest.entry(digest).or_default().push(id);
        (id, true)
    }

    pub fn with_label(&mut self, id: u32, label: impl Into<String>) {
        if let Some(e) = self.entries.get_mut(id as usize) {
            e.label = label.into();
        }
    }

    /// Record what the term does over a probe battery.
    pub fn observe(&mut self, id: u32, behaviour: Vec<u64>) {
        let key = behaviour_key(&behaviour);
        if let Some(e) = self.entries.get_mut(id as usize) {
            if e.behaviour.is_some() {
                return;
            }
            e.behaviour = Some(behaviour);
        }
        self.by_behaviour.entry(key).or_default().push(id);
    }

    /// Smallest term with this exact behaviour, if any is known.
    pub fn representative(&self, behaviour: &[u64]) -> Option<u32> {
        let ids = self.by_behaviour.get(&behaviour_key(behaviour))?;
        ids.iter()
            .copied()
            .filter(|id| {
                self.entries[*id as usize]
                    .behaviour
                    .as_deref()
                    .map(|b| b == behaviour)
                    .unwrap_or(false)
            })
            .min_by_key(|id| {
                let e = &self.entries[*id as usize];
                (e.term.size(), e.digest)
            })
    }

    pub fn find(&self, term: &Term) -> Option<u32> {
        let d = term.digest();
        self.by_digest
            .get(&d)?
            .iter()
            .copied()
            .find(|id| &self.entries[*id as usize].term == term)
    }

    pub fn note_use(&mut self, id: u32) {
        if let Some(e) = self.entries.get_mut(id as usize) {
            e.uses += 1;
        }
    }

    pub fn get(&self, id: u32) -> Option<&Entry> {
        self.entries.get(id as usize)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Total intern attempts, including repeats. `len` over this is the hit
    /// rate of structural dedupe.
    pub fn interned(&self) -> u64 {
        self.interned
    }

    pub fn classes(&self) -> usize {
        self.by_behaviour.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }
}
