//! Provenance for acquired visual knowledge.
//!
//! Every abstraction and every experiment carries where it came from and which
//! record it descends from. Records are chained: each one's digest includes the
//! previous digest, so a rewritten line no longer verifies even though the JSON
//! still parses. This is the same mechanism the L0 ledger uses, applied to the
//! knowledge store rather than to the substrate's own log.

use serde::{Deserialize, Serialize};

use crate::l0::ledger::canonical_json;
use crate::util::sha256::digest_hex;
use crate::util::time::now_ms;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    /// Where this knowledge came from: a prompt digest, an experiment id, or an
    /// import. Never empty — an unsourced abstraction is not admissible.
    pub source: String,
    /// Which generation of the system produced it.
    pub generation: u8,
    pub created_ms: u64,
    /// The digest of the record this one was derived from, if any.
    pub parent: Option<String>,
    pub digest: String,
}

impl Provenance {
    /// Propose provenance for a body about to be recorded. The digest is filled
    /// in by the store when the record is appended, because it includes the chain
    /// link; this constructor fixes the human-meaningful fields.
    pub fn new(source: impl Into<String>, generation: u8, parent: Option<String>) -> Provenance {
        Provenance {
            source: source.into(),
            generation,
            created_ms: now_ms() as u64,
            parent,
            digest: String::new(),
        }
    }

    pub fn sourced(&self) -> bool {
        !self.source.trim().is_empty()
    }
}

pub fn digest_of(prev: &str, kind: &str, body: &serde_json::Value) -> String {
    digest_hex(format!("{prev}\u{1f}{kind}\u{1f}{}", canonical_json(body)).as_bytes())
}

/// One link in the chain, as it is written to disk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub seq: u64,
    pub prev: String,
    pub kind: String,
    pub body: serde_json::Value,
    pub hash: String,
}

impl Envelope {
    pub fn new(seq: u64, prev: String, kind: &str, body: serde_json::Value) -> Envelope {
        let hash = digest_of(&prev, kind, &body);
        Envelope {
            seq,
            prev,
            kind: kind.to_string(),
            body,
            hash,
        }
    }

    /// Recompute the digest from the body and compare. Detects an edited body.
    pub fn verifies(&self) -> bool {
        digest_of(&self.prev, &self.kind, &self.body) == self.hash
    }
}

/// Verify a whole loaded chain: every link is intact and every record points at
/// the one before it.
pub fn verify_chain(lines: &[Envelope]) -> Result<(), String> {
    let mut prev = "genesis".to_string();
    for (i, l) in lines.iter().enumerate() {
        if l.seq != i as u64 {
            return Err(format!("sequence gap at {i}: found {}", l.seq));
        }
        if l.prev != prev {
            return Err(format!("broken link at {i}"));
        }
        if !l.verifies() {
            return Err(format!("hash mismatch at {i}"));
        }
        prev = l.hash.clone();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_chain_verifies_and_a_mutated_body_does_not() {
        let a = Envelope::new(0, "genesis".into(), "promote", json!({"k": 1}));
        let b = Envelope::new(1, a.hash.clone(), "promote", json!({"k": 2}));
        assert!(verify_chain(&[a.clone(), b.clone()]).is_ok());

        let mut edited = b.clone();
        edited.body = json!({"k": 3});
        assert!(!edited.verifies());
        assert!(verify_chain(&[a, edited]).is_err());
    }

    #[test]
    fn a_later_record_cannot_reuse_an_earlier_link() {
        let a = Envelope::new(0, "genesis".into(), "attempt", json!({"n": 1}));
        let mut b = Envelope::new(1, "genesis".into(), "attempt", json!({"n": 2}));
        // Re-chain it to look plausible on its own; the sequence still passes but
        // the store's link check refuses it.
        b.hash = digest_of(&b.prev, &b.kind, &b.body);
        assert!(b.verifies());
        assert!(verify_chain(&[a, b]).is_err());
    }

    #[test]
    fn provenance_must_name_a_source() {
        let p = Provenance::new("prompt:abc", 2, None);
        assert!(p.sourced());
        assert!(p.generation == 2);
        let empty = Provenance::new("  ", 1, None);
        assert!(!empty.sourced());
    }
}
