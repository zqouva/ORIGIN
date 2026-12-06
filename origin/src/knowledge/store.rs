//! The knowledge store: append-only, chained, per-feature versioned.
//!
//! Format is one JSON record per line:
//!
//! ```text
//!   {"seq":0,"prev":"genesis","kind":"promote","body":{...},"hash":"..."}
//! ```
//!
//! Nothing is ever rewritten. A rollback appends a record that points at an older
//! version; the older version's own record stays exactly as it was, so the history
//! of what was believed and when is still readable. A line that fails to parse or
//! whose digest does not match is skipped and counted, not repaired: silently
//! accepting a damaged record is how a knowledge base starts lying.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::abstraction::Abstraction;
use super::experiment::Experiment;
use super::provenance::{digest_of, Envelope, Provenance};
use super::AttemptRecord;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VersionInfo {
    pub version: u32,
    pub total: f32,
    pub support: u32,
    pub active: bool,
    pub created_ms: u64,
    pub digest: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stats {
    pub attempts: usize,
    pub rejected_attempts: usize,
    pub keys: usize,
    pub active: usize,
    pub versions: usize,
    pub experiments: usize,
    pub retained_experiments: usize,
    pub corrupt: usize,
    pub chain_breaks: usize,
}

pub struct Store {
    dir: PathBuf,
    path: PathBuf,
    seq: u64,
    prev: String,
    corrupt: usize,
    chain_breaks: usize,
    envelopes: Vec<Envelope>,
    attempts: Vec<AttemptRecord>,
    experiments: Vec<Experiment>,
    versions: BTreeMap<String, Vec<Abstraction>>,
    active: BTreeMap<String, u32>,
}

impl Store {
    /// Open (or create) a store rooted at `dir`.
    pub fn open(dir: impl AsRef<Path>) -> Result<Store, String> {
        let dir = dir.as_ref().to_path_buf();
        fs::create_dir_all(&dir).map_err(|e| format!("knowledge dir: {e}"))?;
        let path = dir.join("knowledge.jsonl");
        let mut store = Store {
            dir,
            path,
            seq: 0,
            prev: "genesis".to_string(),
            corrupt: 0,
            chain_breaks: 0,
            envelopes: Vec::new(),
            attempts: Vec::new(),
            experiments: Vec::new(),
            versions: BTreeMap::new(),
            active: BTreeMap::new(),
        };
        store.load()?;
        Ok(store)
    }

    fn load(&mut self) -> Result<(), String> {
        if !self.path.exists() {
            return Ok(());
        }
        let file = File::open(&self.path).map_err(|e| format!("knowledge open: {e}"))?;
        for line in BufReader::new(file).lines() {
            let Ok(line) = line else {
                self.corrupt += 1;
                break;
            };
            if line.trim().is_empty() {
                continue;
            }
            let env = match serde_json::from_str::<Envelope>(&line) {
                Ok(e) => e,
                Err(_) => {
                    self.corrupt += 1;
                    continue;
                }
            };
            if !env.verifies() {
                // An edited or truncated record. Skip it, count it, keep going:
                // later records may still be valid and independently verifiable.
                self.corrupt += 1;
                continue;
            }
            let expected_prev = self
                .envelopes
                .last()
                .map(|e| e.hash.clone())
                .unwrap_or_else(|| "genesis".to_string());
            if env.prev != expected_prev {
                // The body is self-consistent but the chain is not; typical after
                // a skipped corrupt line. Recorded, not silently smoothed over.
                self.chain_breaks += 1;
            }
            self.apply(&env);
            self.prev = env.hash.clone();
            self.seq = env.seq + 1;
            self.envelopes.push(env);
        }
        self.refresh_active();
        Ok(())
    }

    fn apply(&mut self, env: &Envelope) {
        match env.kind.as_str() {
            "attempt" => {
                if let Ok(a) = serde_json::from_value::<AttemptRecord>(env.body.clone()) {
                    self.attempts.push(a);
                } else {
                    self.corrupt += 1;
                }
            }
            "promote" => {
                if let Ok(mut ab) = serde_json::from_value::<Abstraction>(env.body.clone()) {
                    ab.active = false;
                    let entry = self.versions.entry(ab.key.clone()).or_default();
                    if !entry.iter().any(|v| v.version == ab.version) {
                        entry.push(ab.clone());
                        entry.sort_by_key(|v| v.version);
                    }
                    self.active.insert(ab.key.clone(), ab.version);
                } else {
                    self.corrupt += 1;
                }
            }
            "rollback" => {
                let key = env.body["key"].as_str().unwrap_or("").to_string();
                let version = env.body["version"].as_u64().unwrap_or(0) as u32;
                if key.is_empty() || !self.has_version(&key, version) {
                    self.corrupt += 1;
                    return;
                }
                self.active.insert(key, version);
            }
            "experiment" => {
                if let Ok(e) = serde_json::from_value::<Experiment>(env.body.clone()) {
                    self.experiments.push(e);
                } else {
                    self.corrupt += 1;
                }
            }
            _ => self.corrupt += 1,
        }
    }

    fn has_version(&self, key: &str, version: u32) -> bool {
        self.versions
            .get(key)
            .map(|v| v.iter().any(|a| a.version == version))
            .unwrap_or(false)
    }

    fn refresh_active(&mut self) {
        let active = self.active.clone();
        for (key, list) in self.versions.iter_mut() {
            let current = active.get(key).copied().unwrap_or(0);
            for ab in list.iter_mut() {
                ab.active = ab.version == current;
            }
        }
    }

    fn append(&mut self, kind: &str, body: serde_json::Value) -> Result<Envelope, String> {
        let env = Envelope::new(self.seq, self.prev.clone(), kind, body);
        let line = serde_json::to_string(&env).map_err(|e| format!("encode record: {e}"))?;
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| format!("knowledge append: {e}"))?;
        f.write_all(line.as_bytes())
            .and_then(|_| f.write_all(b"\n"))
            .and_then(|_| f.sync_all())
            .map_err(|e| format!("knowledge write: {e}"))?;
        self.seq += 1;
        self.prev = env.hash.clone();
        Ok(env)
    }

    /// Record one generation attempt, accepted or not. Rejected attempts are the
    /// evidence that later refinement uses to avoid repeating a bad change.
    pub fn record(&mut self, record: AttemptRecord) -> Result<(), String> {
        let body = serde_json::to_value(&record).map_err(|e| e.to_string())?;
        self.append("attempt", body)?;
        self.attempts.push(record);
        Ok(())
    }

    /// Install a measured-above-threshold parameter set as a new version.
    ///
    /// The version number is assigned here, not by the caller. Provenance must
    /// name a source; an abstraction with no provenance is refused.
    pub fn promote(&mut self, mut abstraction: Abstraction) -> Result<u32, String> {
        if !abstraction.provenance.sourced() {
            return Err("an abstraction without provenance cannot be promoted".into());
        }
        let next = self
            .versions
            .get(&abstraction.key)
            .and_then(|v| v.iter().map(|a| a.version).max())
            .map(|v| v + 1)
            .unwrap_or(1);
        abstraction.version = next;
        let content = serde_json::json!({
            "key": abstraction.key,
            "version": abstraction.version,
            "knobs": abstraction.knobs,
            "scores": abstraction.scores,
            "total": abstraction.total,
        });
        // Content digest is chained to the record this one follows, before the
        // record itself is written, so it cannot be circular.
        abstraction.provenance.digest = digest_of(&self.prev, "abstraction", &content);
        abstraction.active = true;

        let body = serde_json::to_value(&abstraction).map_err(|e| e.to_string())?;
        self.append("promote", body)?;
        let entry = self.versions.entry(abstraction.key.clone()).or_default();
        entry.push(abstraction.clone());
        entry.sort_by_key(|a| a.version);
        self.active.insert(abstraction.key.clone(), next);
        self.refresh_active();
        Ok(next)
    }

    /// Convenience for the generation path: promote a measured knob vector
    /// without the caller having to assemble an `Abstraction` and a `Provenance`.
    /// `source` must say where the measurement came from (a prompt digest is the
    /// usual answer).
    pub fn promote_measured(
        &mut self,
        key: &str,
        knobs: BTreeMap<String, f32>,
        scores: BTreeMap<String, f32>,
        total: f32,
        source: &str,
    ) -> Result<u32, String> {
        let provenance = Provenance::new(source, 1, None);
        self.promote(Abstraction::new(key, knobs, scores, total, provenance))
    }

    /// Point `key` back at an existing version. The newer versions stay in the
    /// store; nothing is deleted and no record is rewritten.
    pub fn rollback(&mut self, key: &str, version: u32) -> Result<bool, String> {
        if !self.has_version(key, version) {
            return Ok(false);
        }
        let body = serde_json::json!({"key": key, "version": version});
        self.append("rollback", body)?;
        self.active.insert(key.to_string(), version);
        self.refresh_active();
        Ok(true)
    }

    pub fn record_experiment(&mut self, experiment: &Experiment) -> Result<(), String> {
        let body = serde_json::to_value(experiment).map_err(|e| e.to_string())?;
        self.append("experiment", body)?;
        self.experiments.push(experiment.clone());
        Ok(())
    }

    /// The version the store currently resolves for `key`.
    pub fn lookup(&self, key: &str) -> Option<&Abstraction> {
        let version = *self.active.get(key)?;
        self.versions
            .get(key)?
            .iter()
            .find(|a| a.version == version)
    }

    /// The knobs retrieval is allowed to offer: a *seed* for construction, never
    /// an override of a measurement taken in the current run.
    pub fn seed(&self, key: &str) -> Option<&BTreeMap<String, f32>> {
        self.lookup(key).map(|a| &a.knobs)
    }

    pub fn versions(&self, key: &str) -> Vec<VersionInfo> {
        self.versions
            .get(key)
            .map(|list| {
                list.iter()
                    .map(|a| VersionInfo {
                        version: a.version,
                        total: a.total,
                        support: a.support,
                        active: a.active,
                        created_ms: a.provenance.created_ms,
                        digest: a.provenance.digest.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn attempts(&self) -> &[AttemptRecord] {
        &self.attempts
    }

    pub fn experiments(&self) -> &[Experiment] {
        &self.experiments
    }

    pub fn stats(&self) -> Stats {
        Stats {
            attempts: self.attempts.len(),
            rejected_attempts: self.attempts.iter().filter(|a| !a.accepted).count(),
            keys: self.active.len(),
            active: self
                .active
                .keys()
                .filter(|k| self.lookup(k).is_some())
                .count(),
            versions: self.versions.values().map(|v| v.len()).sum(),
            experiments: self.experiments.len(),
            retained_experiments: self.experiments.iter().filter(|e| e.retained()).count(),
            corrupt: self.corrupt,
            chain_breaks: self.chain_breaks,
        }
    }

    /// Re-check the stored chain. A store with skipped corrupt lines reports the
    /// break rather than claiming the remaining records are pristine.
    pub fn verify(&self) -> Result<(), String> {
        if self.chain_breaks > 0 || self.corrupt > 0 {
            return Err(format!(
                "{} corrupt record(s), {} broken link(s)",
                self.corrupt, self.chain_breaks
            ));
        }
        let mut prev = "genesis".to_string();
        for (i, env) in self.envelopes.iter().enumerate() {
            if !env.verifies() {
                return Err(format!("record {i} does not verify"));
            }
            if env.prev != prev {
                return Err(format!("record {i} does not follow its predecessor"));
            }
            prev = env.hash.clone();
        }
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge::provenance::Provenance;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "origin-knowledge-{tag}-{}-{}-{n}",
            std::process::id(),
            crate::util::time::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn attempt(key: &str, total: f32, accepted: bool) -> AttemptRecord {
        AttemptRecord {
            key: key.to_string(),
            prompt_digest: "prompt:test".into(),
            knobs: BTreeMap::from([("hair.length".to_string(), 1.0)]),
            scores: BTreeMap::from([("structure".to_string(), total)]),
            total,
            accepted,
            violations: if accepted { vec![] } else { vec!["separated/hair".into()] },
            duration_ms: 12,
            generation: 1,
        }
    }

    fn abstraction(key: &str, total: f32, knob: f32) -> Abstraction {
        Abstraction::new(
            key,
            BTreeMap::from([("hair.length".to_string(), knob)]),
            BTreeMap::from([("structure".to_string(), total)]),
            total,
            Provenance::new("prompt:test", 1, None),
        )
    }

    #[test]
    fn promote_lookup_and_the_newer_version_wins() {
        let dir = temp_dir("promote");
        let mut s = Store::open(&dir).unwrap();
        assert_eq!(s.promote(abstraction("k1", 0.5, 0.8)).unwrap(), 1);
        assert_eq!(s.promote(abstraction("k1", 0.7, 1.4)).unwrap(), 2);
        let active = s.lookup("k1").unwrap();
        assert_eq!(active.version, 2);
        assert_eq!(active.knobs["hair.length"], 1.4);
        assert_eq!(s.versions("k1").len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rollback_restores_the_older_knobs_and_keeps_the_newer_version() {
        let dir = temp_dir("rollback");
        let mut s = Store::open(&dir).unwrap();
        s.promote(abstraction("k1", 0.5, 0.8)).unwrap();
        s.promote(abstraction("k1", 0.7, 1.4)).unwrap();
        assert!(s.rollback("k1", 1).unwrap());
        let active = s.lookup("k1").unwrap();
        assert_eq!(active.version, 1);
        assert_eq!(active.knobs["hair.length"], 0.8);
        // The newer version is still there and can be restored again.
        assert_eq!(s.versions("k1").len(), 2);
        assert!(s.rollback("k1", 2).unwrap());
        assert_eq!(s.lookup("k1").unwrap().version, 2);
        assert!(!s.rollback("k1", 99).unwrap());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_survives_reopening_the_store() {
        let dir = temp_dir("reopen");
        {
            let mut s = Store::open(&dir).unwrap();
            s.promote(abstraction("k1", 0.5, 0.8)).unwrap();
            s.record(attempt("k1", 0.5, true)).unwrap();
            s.record(attempt("k1", 0.2, false)).unwrap();
        }
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.lookup("k1").unwrap().knobs["hair.length"], 0.8);
        assert_eq!(s.stats().attempts, 2);
        assert_eq!(s.stats().rejected_attempts, 1);
        assert!(s.verify().is_ok(), "{:?}", s.verify());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_corrupt_line_is_skipped_and_counted() {
        let dir = temp_dir("corrupt");
        let path = {
            let mut s = Store::open(&dir).unwrap();
            s.promote(abstraction("k1", 0.5, 0.8)).unwrap();
            s.path().to_path_buf()
        };
        // Append a line that is not a record, then a valid one written by a fresh
        // store session so the chain continuation is genuine.
        {
            let mut f = OpenOptions::new().append(true).open(&path).unwrap();
            f.write_all(b"{ this is not a record }\n").unwrap();
        }
        {
            let mut s = Store::open(&dir).unwrap();
            s.promote(abstraction("k2", 0.6, 1.1)).unwrap();
        }
        let s = Store::open(&dir).unwrap();
        assert!(s.stats().corrupt >= 1, "{:?}", s.stats());
        assert_eq!(s.lookup("k1").unwrap().version, 1);
        assert_eq!(s.lookup("k2").unwrap().version, 1);
        assert!(s.verify().is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tampered_record_does_not_verify() {
        let dir = temp_dir("tamper");
        let path = {
            let mut s = Store::open(&dir).unwrap();
            s.promote(abstraction("k1", 0.5, 0.8)).unwrap();
            s.path().to_path_buf()
        };
        let text = fs::read_to_string(&path).unwrap();
        // Rewrite a body value without recomputing the hash.
        let forged = text.replace("\"total\":0.5", "\"total\":0.95");
        assert_ne!(text, forged, "test did not find the value to forge");
        fs::write(&path, forged).unwrap();
        let s = Store::open(&dir).unwrap();
        assert!(s.lookup("k1").is_none(), "a forged record was accepted");
        assert!(s.stats().corrupt >= 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unsourced_abstraction_is_refused() {
        let dir = temp_dir("nosource");
        let mut s = Store::open(&dir).unwrap();
        let mut ab = abstraction("k1", 0.5, 0.8);
        ab.provenance.source = "  ".into();
        assert!(s.promote(ab).is_err());
        assert_eq!(s.stats().versions, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn experiments_are_recorded_with_their_decision() {
        let dir = temp_dir("exp");
        let mut s = Store::open(&dir).unwrap();
        let mut e = Experiment::new(
            "e1",
            "k1",
            "longer hair separates the silhouette",
            BTreeMap::from([("hair.length".to_string(), 1.0)]),
            BTreeMap::from([("hair.length".to_string(), 1.3)]),
        );
        e.run(|k| k["hair.length"] * 0.5, 0.05);
        s.record_experiment(&e).unwrap();
        assert_eq!(s.stats().experiments, 1);
        assert_eq!(s.stats().retained_experiments, 1);
        let reopened = Store::open(&dir).unwrap();
        assert!(reopened.experiments()[0].retained());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_convenience_promotion_measures_and_versions() {
        let dir = temp_dir("convenience");
        let mut s = Store::open(&dir).unwrap();
        let v = s
            .promote_measured(
                "k1",
                BTreeMap::from([("head.scale".to_string(), 1.05)]),
                BTreeMap::from([("structure".to_string(), 0.81)]),
                0.81,
                "prompt:abc",
            )
            .unwrap();
        assert_eq!(v, 1);
        assert_eq!(s.seed("k1").unwrap()["head.scale"], 1.05);
        assert_eq!(s.lookup("k1").unwrap().provenance.source, "prompt:abc");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lookup_of_an_unknown_key_is_none_not_empty_knobs() {
        let dir = temp_dir("unknown");
        let s = Store::open(&dir).unwrap();
        assert!(s.lookup("nope").is_none());
        assert!(s.seed("nope").is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
