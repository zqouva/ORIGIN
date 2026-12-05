//! L0.6 — the evidence ledger.
//!
//! Append-only, hash-chained, torn-tail tolerant. Every higher layer that wants
//! to claim it *knows* something writes here first: a record is the only proof
//! that an assertion was ever made, and the chain is the only reason to believe
//! the file was not edited afterwards.

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::util::sha256::digest_hex;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub seq: u64,
    pub id: String,
    pub kind: String,
    pub at: String,
    pub prev: String,
    pub hash: String,
    pub body: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LedgerError {
    Torn { at_line: usize },
    Tampered { at_seq: u64, why: &'static str },
    Io(String),
}

impl std::fmt::Display for LedgerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LedgerError::Torn { at_line } => write!(f, "torn tail at line {at_line}"),
            LedgerError::Tampered { at_seq, why } => write!(f, "tampered at seq {at_seq}: {why}"),
            LedgerError::Io(m) => write!(f, "io: {m}"),
        }
    }
}

/// `sha256(prev || 0x1f || kind || 0x1f || canonical(body))`
fn chain_hash(prev: &str, kind: &str, body: &serde_json::Value) -> String {
    let canonical = canonical_json(body);
    digest_hex(format!("{prev}\u{1f}{kind}\u{1f}{canonical}").as_bytes())
}

/// Deterministic JSON rendering: object keys sorted, no whitespace. The ledger's
/// integrity must not depend on a map's iteration order.
pub fn canonical_json(v: &serde_json::Value) -> String {
    fn go(v: &serde_json::Value, out: &mut String) {
        match v {
            serde_json::Value::Object(m) => {
                let mut keys: Vec<&String> = m.keys().collect();
                keys.sort();
                out.push('{');
                for (i, k) in keys.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(k).unwrap_or_default());
                    out.push(':');
                    go(&m[*k], out);
                }
                out.push('}');
            }
            serde_json::Value::Array(a) => {
                out.push('[');
                for (i, x) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    go(x, out);
                }
                out.push(']');
            }
            other => out.push_str(&serde_json::to_string(other).unwrap_or_default()),
        }
    }
    let mut s = String::new();
    go(v, &mut s);
    s
}

pub struct Ledger {
    path: PathBuf,
    records: Vec<Record>,
    rejected_lines: usize,
    torn: bool,
}

impl Ledger {
    pub fn open(path: impl AsRef<Path>) -> Result<Ledger, LedgerError> {
        let path = path.as_ref().to_path_buf();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| LedgerError::Io(e.to_string()))?;
        }
        let mut records: Vec<Record> = Vec::new();
        let mut rejected_lines = 0usize;
        let mut torn = false;
        if path.exists() {
            let file = File::open(&path).map_err(|e| LedgerError::Io(e.to_string()))?;
            for (i, line) in BufReader::new(file).lines().enumerate() {
                let Ok(line) = line else {
                    break;
                };
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<Record>(&line) {
                    Ok(r) => records.push(r),
                    Err(_) => {
                        // A torn tail is expected after a crash: everything from
                        // here on is discarded, and we remember that we did.
                        rejected_lines += 1;
                        let _ = i;
                        torn = true;
                        break;
                    }
                }
            }
        }
        let ledger = Ledger {
            path,
            records,
            rejected_lines,
            torn,
        };
        Ok(ledger)
    }

    pub fn verify(&self) -> Result<(), LedgerError> {
        let mut prev = "genesis".to_string();
        for (i, r) in self.records.iter().enumerate() {
            if r.seq != i as u64 {
                return Err(LedgerError::Tampered {
                    at_seq: r.seq,
                    why: "sequence gap",
                });
            }
            if r.prev != prev {
                return Err(LedgerError::Tampered {
                    at_seq: r.seq,
                    why: "broken link",
                });
            }
            let want = chain_hash(&r.prev, &r.kind, &r.body);
            if want != r.hash {
                return Err(LedgerError::Tampered {
                    at_seq: r.seq,
                    why: "hash mismatch",
                });
            }
            prev = r.hash.clone();
        }
        Ok(())
    }

    pub fn append(&mut self, kind: &str, body: serde_json::Value) -> Result<Record, LedgerError> {
        let seq = self.records.len() as u64;
        let prev = self
            .records
            .last()
            .map(|r| r.hash.clone())
            .unwrap_or_else(|| "genesis".to_string());
        let hash = chain_hash(&prev, kind, &body);
        let record = Record {
            seq,
            id: hash[..16].to_string(),
            kind: kind.to_string(),
            at: crate::util::time::now_iso(),
            prev,
            hash,
            body,
        };
        let line = serde_json::to_string(&record).map_err(|e| LedgerError::Io(e.to_string()))?;
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| LedgerError::Io(e.to_string()))?;
        f.write_all(line.as_bytes())
            .and_then(|_| f.write_all(b"\n"))
            .and_then(|_| f.sync_all())
            .map_err(|e| LedgerError::Io(e.to_string()))?;
        self.records.push(record.clone());
        Ok(record)
    }

    pub fn records(&self) -> &[Record] {
        &self.records
    }

    pub fn get(&self, id: &str) -> Option<&Record> {
        self.records.iter().find(|r| r.id == id)
    }

    pub fn of_kind(&self, kind: &str) -> Vec<&Record> {
        self.records.iter().filter(|r| r.kind == kind).collect()
    }

    pub fn rejected_lines(&self) -> usize {
        self.rejected_lines
    }

    pub fn was_torn(&self) -> bool {
        self.torn
    }

    pub fn bytes(&self) -> u64 {
        fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Drop records that fail verification from the in-memory view. Rewriting
    /// the file would be a destructive act; ORIGIN refuses to hide evidence, so
    /// it reports the prefix instead.
    pub fn trusted_prefix(&self) -> usize {
        let mut prev = "genesis".to_string();
        for (i, r) in self.records.iter().enumerate() {
            if r.prev != prev || chain_hash(&r.prev, &r.kind, &r.body) != r.hash {
                return i;
            }
            prev = r.hash.clone();
        }
        self.records.len()
    }
}
