//! L2 — the knowledge and evidence ledger.
//!
//! L2 is the only layer that may claim a fact, and it can only do so with
//! evidence attached. A claim without evidence is not a weaker claim; it is a
//! different kind of thing, and the type says so.

use serde::{Deserialize, Serialize};

use crate::l0::ledger::{Ledger, LedgerError, Record};
use crate::l0::trace::Provenance;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Claim {
    pub id: String,
    pub subject: String,
    pub relation: String,
    pub object: serde_json::Value,
    pub provenance: Provenance,
    pub at: String,
    /// How many independent observations back it. One is a hypothesis; a dozen
    /// from different mechanisms is a working belief.
    pub support: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evidence {
    pub claim: String,
    pub provenance: Provenance,
    pub note: String,
    pub at: String,
}

pub struct Knowledge {
    ledger: Ledger,
}

impl Knowledge {
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Knowledge, LedgerError> {
        Ok(Knowledge {
            ledger: Ledger::open(path)?,
        })
    }

    pub fn assert(
        &mut self,
        subject: &str,
        relation: &str,
        object: serde_json::Value,
        provenance: Provenance,
    ) -> Result<Claim, LedgerError> {
        let rec = self.ledger.append(
            "claim",
            serde_json::json!({
                "subject": subject,
                "relation": relation,
                "object": object,
                "provenance": provenance,
            }),
        )?;
        Ok(Claim {
            id: rec.id.clone(),
            subject: subject.to_string(),
            relation: relation.to_string(),
            object,
            provenance,
            at: rec.at,
            support: 1,
        })
    }

    pub fn remember(&mut self, kind: &str, body: serde_json::Value) -> Result<Record, LedgerError> {
        self.ledger.append(kind, body)
    }

    pub fn claims(&self) -> Vec<Claim> {
        let mut out: Vec<Claim> = Vec::new();
        for r in self.ledger.of_kind("claim") {
            let subject = r.body["subject"].as_str().unwrap_or("").to_string();
            let relation = r.body["relation"].as_str().unwrap_or("").to_string();
            let object = r.body["object"].clone();
            let provenance = serde_json::from_value(r.body["provenance"].clone())
                .unwrap_or(Provenance::Derived {
                    mechanism: "unknown".into(),
                    fuel: 0,
                });
            let support = self
                .ledger
                .of_kind("claim")
                .iter()
                .filter(|c| {
                    c.body["subject"] == r.body["subject"]
                        && c.body["relation"] == r.body["relation"]
                        && c.body["object"] == r.body["object"]
                })
                .count() as u32;
            out.push(Claim {
                id: r.id.clone(),
                subject,
                relation,
                object,
                provenance,
                at: r.at.clone(),
                support,
            });
        }
        out
    }

    pub fn about(&self, subject: &str) -> Vec<Claim> {
        self.claims()
            .into_iter()
            .filter(|c| c.subject.eq_ignore_ascii_case(subject))
            .collect()
    }

    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    pub fn ledger_mut(&mut self) -> &mut Ledger {
        &mut self.ledger
    }

    /// Everything published under a kind, newest first. Used by the gallery and
    /// by the public feed, which are records before they are views.
    pub fn kind(&self, kind: &str) -> Vec<Record> {
        let mut v: Vec<Record> = self.ledger.of_kind(kind).into_iter().cloned().collect();
        v.reverse();
        v
    }
}
