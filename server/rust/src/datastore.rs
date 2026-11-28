//! ORIGIN's own datastore.
//!
//! A single append-only log of checksummed records, replayed on start, compacted
//! on demand. No database engine, no dependency: this is the storage layer the
//! architecture owns, so a learned structure is durable rather than living for
//! one request.
//!
//! Format, one record per line:
//!
//! ```text
//! <64 hex chars: sha256 of the JSON that follows> <JSON object>
//! ```
//!
//! Why this shape:
//!
//! * **Crash safety.** A torn tail (power loss mid-write) fails its checksum and
//!   is cut back to the last good record; earlier evidence is never lost.
//! * **Portability.** The log is text. It can be copied off a host whose disk is
//!   ephemeral, attached to a project, or shipped in a `.origin` pack later.
//! * **Inspectability.** Every stored structure can be read by eye, which is a
//!   requirement of the project, not a nicety.
//! * **Append cost.** Writing one record is one `write` plus `fsync`, no rewrite
//!   of the whole corpus. The previous JSON-blob approach rewrote everything.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::social::sha256;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub kind: String,
    pub created: String,
    pub body: serde_json::Value,
}

struct Inner {
    /// Latest record per id, in insertion order.
    records: Vec<Record>,
    /// Records discarded because their checksum or parse failed.
    rejected: usize,
    /// Bytes of the log at last replay.
    bytes: u64,
}

pub struct Datastore {
    dir: PathBuf,
    inner: Mutex<Inner>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl Datastore {
    pub fn open(dir: impl AsRef<Path>) -> std::io::Result<Arc<Datastore>> {
        let dir = dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&dir)?;
        let log_path = dir.join("origin.log");
        let raw = std::fs::read(&log_path).unwrap_or_default();

        let mut records: Vec<Record> = Vec::new();
        let mut rejected = 0usize;
        let mut good_bytes = 0usize;

        let mut offset = 0usize;
        while offset < raw.len() {
            let end = raw[offset..]
                .iter()
                .position(|b| *b == b'\n')
                .map(|p| offset + p)
                .unwrap_or(raw.len());
            let line = &raw[offset..end];
            if line.is_empty() {
                offset = end + 1;
                continue;
            }
            let parsed = std::str::from_utf8(line).ok().and_then(|s| {
                let (sum, json) = s.split_once(' ')?;
                if sum.len() != 64 {
                    return None;
                }
                let want = hex(&sha256(json.as_bytes()));
                if want != sum {
                    return None;
                }
                serde_json::from_str::<Record>(json).ok()
            });
            match parsed {
                Some(rec) => {
                    xor_insert(&mut records, rec);
                    good_bytes = end + 1;
                }
                None => {
                    // Torn tail or corruption. Everything before it is intact;
                    // stop here so the file can be cut back to `good_bytes`.
                    rejected += 1;
                    break;
                }
            }
            offset = end + 1;
        }

        if rejected > 0 {
            // Cut the damaged tail so the next append starts from clean bytes.
            if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&log_path) {
                let _ = f.set_len(good_bytes as u64);
            }
        }

        Ok(Arc::new(Datastore {
            dir,
            inner: Mutex::new(Inner { records, rejected, bytes: good_bytes as u64 }),
        }))
    }

    fn log_path(&self) -> PathBuf {
        self.dir.join("origin.log")
    }

    pub fn append(
        &self,
        kind: &str,
        id: Option<String>,
        body: serde_json::Value,
    ) -> Result<Record, String> {
        let rec = Record {
            id: id.unwrap_or_else(|| {
                let seed = format!("{}{}{}", kind, crate::now_iso8601(), body);
                hex(&sha256(seed.as_bytes()))[..16].to_string()
            }),
            kind: kind.to_string(),
            created: crate::now_iso8601(),
            body,
        };
        let json = serde_json::to_string(&rec).map_err(|e| format!("serialise: {e}"))?;
        let line = format!("{} {}\n", hex(&sha256(json.as_bytes())), json);

        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log_path())
            .map_err(|e| format!("open log: {e}"))?;
        f.write_all(line.as_bytes()).map_err(|e| format!("write: {e}"))?;
        // Durable before we admit it happened.
        f.sync_data().map_err(|e| format!("fsync: {e}"))?;

        let mut inner = self.lock();
        inner.bytes += line.len() as u64;
        xor_insert(&mut inner.records, rec.clone());
        Ok(rec)
    }

    pub fn list(&self, kind: Option<&str>) -> Vec<Record> {
        let inner = self.lock();
        inner
            .records
            .iter()
            .filter(|r| kind.map(|k| r.kind == k).unwrap_or(true))
            .cloned()
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<Record> {
        self.lock().records.iter().find(|r| r.id == id).cloned()
    }

    /// Number of stored records, bytes on disk, and how many lines were rejected
    /// at load. The rejected count is surfaced rather than hidden.
    pub fn stats(&self) -> serde_json::Value {
        let inner = self.lock();
        let mut kinds = serde_json::Map::new();
        for r in inner.records.iter() {
            let next = kinds.get(&r.kind).and_then(|v| v.as_u64()).unwrap_or(0) + 1;
            kinds.insert(r.kind.clone(), serde_json::json!(next));
        }
        serde_json::json!({
            "records": inner.records.len(),
            "bytes": inner.bytes,
            "rejected_lines": inner.rejected,
            "path": self.log_path().to_string_lossy(),
            "kinds": kinds,
        })
    }

    /// Rewrite the log with one record per id. Returns the bytes saved.
    pub fn compact(&self) -> Result<i64, String> {
        let mut inner = self.lock();
        let snapshot_path = self.dir.join("origin.log.compact");
        let mut out = Vec::new();
        for rec in inner.records.iter() {
            let json = serde_json::to_string(rec).map_err(|e| format!("serialise: {e}"))?;
            out.extend_from_slice(format!("{} {}\n", hex(&sha256(json.as_bytes())), json).as_bytes());
        }
        let before = inner.bytes as i64;
        std::fs::write(&snapshot_path, &out).map_err(|e| format!("write snapshot: {e}"))?;
        std::fs::rename(&snapshot_path, self.log_path()).map_err(|e| format!("commit: {e}"))?;
        inner.bytes = out.len() as u64;
        Ok(before - out.len() as i64)
    }

    /// The whole store as checksummed log text. Copy this off a host whose disk
    /// is ephemeral and import it back anywhere.
    pub fn export(&self) -> String {
        let inner = self.lock();
        let mut out = String::new();
        for rec in inner.records.iter() {
            if let Ok(json) = serde_json::to_string(rec) {
                out.push_str(&format!("{} {}\n", hex(&sha256(json.as_bytes())), json));
            }
        }
        out
    }

    /// Import checksummed lines. Invalid lines are counted, never trusted.
    pub fn import(&self, text: &str) -> Result<(usize, usize), String> {
        let (mut added, mut rejected) = (0usize, 0usize);
        for line in text.lines() {
            let Some((sum, json)) = line.split_once(' ') else {
                rejected += 1;
                continue;
            };
            if sum.len() != 64 || hex(&sha256(json.as_bytes())) != sum {
                rejected += 1;
                continue;
            }
            match serde_json::from_str::<Record>(json) {
                Ok(rec) => {
                    self.append(&rec.kind, Some(rec.id), rec.body)?;
                    added += 1;
                }
                Err(_) => rejected += 1,
            }
        }
        Ok((added, rejected))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }
}

/// Replace an existing record with the same id, otherwise push.
fn xor_insert(records: &mut Vec<Record>, rec: Record) {
    if let Some(slot) = records.iter_mut().find(|r| r.id == rec.id) {
        *slot = rec;
    } else {
        records.push(rec);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("origin-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn survives_a_restart() {
        let dir = tmp("restart");
        {
            let s = Datastore::open(&dir).unwrap();
            s.append("program", Some("p1".into()), serde_json::json!({"text":"inc(x0)"})).unwrap();
            s.append("quotient", Some("q1".into()), serde_json::json!({"states":3})).unwrap();
        }
        let s2 = Datastore::open(&dir).unwrap();
        assert_eq!(s2.list(None).len(), 2);
        assert_eq!(s2.get("p1").unwrap().body["text"], "inc(x0)");
        assert_eq!(s2.stats()["rejected_lines"], 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_torn_tail_keeps_every_complete_record() {
        let dir = tmp("torn");
        {
            let s = Datastore::open(&dir).unwrap();
            s.append("program", Some("a".into()), serde_json::json!({"n":1})).unwrap();
            s.append("program", Some("b".into()), serde_json::json!({"n":2})).unwrap();
        }
        // simulate a crash mid-write: append a partial, unchecksummed line
        let log = dir.join("origin.log");
        let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        f.write_all(b"deadbeef {\"id\":\"c\",\"kind\":\"program\"").unwrap();
        drop(f);

        let s2 = Datastore::open(&dir).unwrap();
        assert_eq!(s2.list(None).len(), 2, "complete records must survive");
        assert_eq!(s2.stats()["rejected_lines"], 1);
        // and the file has been cut back, so a new append is readable again
        s2.append("program", Some("c".into()), serde_json::json!({"n":3})).unwrap();
        drop(s2);
        let s3 = Datastore::open(&dir).unwrap();
        assert_eq!(s3.list(None).len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tampered_bytes_are_rejected_not_trusted() {
        let dir = tmp("tamper");
        {
            let s = Datastore::open(&dir).unwrap();
            s.append("program", Some("a".into()), serde_json::json!({"n":1})).unwrap();
        }
        let log = dir.join("origin.log");
        let text = std::fs::read_to_string(&log).unwrap();
        let tampered = text.replace("\"n\":1", "\"n\":9");
        std::fs::write(&log, tampered).unwrap();

        let s2 = Datastore::open(&dir).unwrap();
        assert_eq!(s2.list(None).len(), 0, "a record that fails its checksum is not evidence");
        assert_eq!(s2.stats()["rejected_lines"], 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_and_import_round_trip() {
        let a = tmp("export-a");
        let b = tmp("export-b");
        let sa = Datastore::open(&a).unwrap();
        sa.append("program", Some("x".into()), serde_json::json!({"v":1})).unwrap();
        let text = sa.export();
        let sb = Datastore::open(&b).unwrap();
        let (added, rejected) = sb.import(&text).unwrap();
        assert_eq!((added, rejected), (1, 0));
        assert_eq!(sb.get("x").unwrap().body["v"], 1);
        // a forged line is refused
        let (_, bad) = sb.import("00 {\"id\":\"y\",\"kind\":\"note\",\"created\":\"x\",\"body\":{}}\n").unwrap();
        assert_eq!(bad, 1);
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn compaction_keeps_the_latest_version() {
        let dir = tmp("compact");
        let s = Datastore::open(&dir).unwrap();
        s.append("program", Some("a".into()), serde_json::json!({"v":1})).unwrap();
        s.append("program", Some("a".into()), serde_json::json!({"v":2})).unwrap();
        let saved = s.compact().unwrap();
        assert!(saved > 0);
        assert_eq!(s.get("a").unwrap().body["v"], 2);
        assert_eq!(s.list(None).len(), 1);
        drop(s);
        let s2 = Datastore::open(&dir).unwrap();
        assert_eq!(s2.get("a").unwrap().body["v"], 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
