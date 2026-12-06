//! The adapter report: everything the inspector found, in one serialisable body.
//!
//! The JSON is a superset of what the interface's LoRA panel already reads
//! (`tensors`, `rank`, `tags`), so the panel keeps working while the report gains
//! provenance (`digest`, `file_bytes`), architecture evidence, per-module detail
//! and the explicit unrecoverable list.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::descriptor::{Descriptor, Unrecoverable};
use super::fingerprint::Architecture;
use super::lora::LoraInfo;
use super::safetensors::Safetensors;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdapterReport {
    pub format: String,
    pub file_bytes: usize,
    /// SHA-256 of the exact bytes inspected. Provenance, not decoration.
    pub digest: String,
    pub tensors: usize,
    /// Minimum rank across paired modules, matching the number the panel shows.
    pub rank: Option<usize>,
    /// Metadata strings the interface displays (tag frequency, tags, output name).
    pub tags: Vec<String>,
    pub architecture: Option<Architecture>,
    pub lora: LoraInfo,
    pub descriptors: Vec<Descriptor>,
    pub unrecoverable: Vec<Unrecoverable>,
    pub notes: Vec<String>,
    /// Always false for now: ORIGIN's native renderer does not execute weights.
    /// The descriptor list is the whole contribution, and saying so here keeps a
    /// caller from treating an import as an activation.
    pub compatible_with_origin: bool,
    pub metadata_keys: Vec<String>,
}

impl AdapterReport {
    pub fn summary(&self) -> String {
        let arch = match &self.architecture {
            Some(a) => format!(
                "consistent with {} (confidence {:.2})",
                a.family, a.confidence
            ),
            None => "architecture not identifiable from tensor names".to_string(),
        };
        if self.lora.is_lora() {
            format!(
                "{} · {} tensor(s) · {} LoRA module(s) · ranks {:?} · {}",
                self.format,
                self.tensors,
                self.lora.pairs.len(),
                self.lora.ranks(),
                arch
            )
        } else {
            format!(
                "{} · {} tensor(s) · no LoRA decomposition found · {}",
                self.format, self.tensors, arch
            )
        }
    }

    pub fn from_parts(
        bytes_len: usize,
        digest: String,
        st: &Safetensors,
        architecture: Option<Architecture>,
        lora: LoraInfo,
        descriptors: Vec<Descriptor>,
        unrecoverable: Vec<Unrecoverable>,
    ) -> AdapterReport {
        let tags = ["ss_tag_frequency", "tags", "ss_output_name"]
            .iter()
            .filter_map(|k| st.metadata.get(*k).map(|v| format!("{k}={v}")))
            .collect::<Vec<_>>();
        let mut notes = Vec::new();
        notes.push(
            "weights were read for structure only; no tensor was executed and nothing was converted \
             into a drawing rule"
                .to_string(),
        );
        if !lora.is_lora() {
            notes.push(
                "no lora_down/lora_up or lora_A/lora_B pairs were found; this is a checkpoint or an \
                 unrelated safetensors file"
                    .to_string(),
            );
        }
        if let Some(a) = &architecture {
            notes.push(format!(
                "architecture is inferred from {} marker(s), not from a hash lookup",
                a.evidence.len()
            ));
        }
        notes.extend(lora.notes.iter().cloned());
        let mut metadata_keys: Vec<String> = st.metadata.keys().cloned().collect();
        metadata_keys.sort();

        AdapterReport {
            format: "safetensors".into(),
            file_bytes: bytes_len,
            digest,
            tensors: st.tensors.len(),
            rank: lora.ranks().first().copied(),
            tags,
            architecture,
            lora,
            descriptors,
            unrecoverable,
            notes,
            compatible_with_origin: false,
            metadata_keys,
        }
    }

    pub fn to_json(&self) -> Value {
        let lora_modules: Vec<Value> = self
            .lora
            .pairs
            .iter()
            .map(|p| {
                json!({
                    "module": p.module,
                    "target": p.target,
                    "rank": p.rank,
                    "in": p.in_dim,
                    "out": p.out_dim,
                    "alpha": p.alpha,
                    "scale": p.scale,
                    "consistent": p.consistent(),
                    "problems": p.problems,
                })
            })
            .collect();
        let architecture = self.architecture.as_ref().map(|a| {
            let blocks: serde_json::Map<String, Value> = a
                .blocks
                .iter()
                .map(|(n, c)| (n.clone(), json!(c)))
                .collect();
            json!({
                "family": a.family,
                "confidence": a.confidence,
                "evidence": a.evidence,
                "blocks": Value::Object(blocks),
                "base_model": a.base_model,
                "components": a.components,
            })
        });
        json!({
            "ok": true,
            "format": self.format,
            "file_bytes": self.file_bytes,
            "digest": self.digest,
            "tensors": self.tensors,
            "rank": self.rank,
            "tags": self.tags,
            "architecture": architecture,
            "lora": {
                "pairs": self.lora.pairs.len(),
                "modules": lora_modules,
                "unpaired": self.lora.unpaired,
                "params": self.lora.params,
                "ranks": self.lora.ranks(),
                "notes": self.lora.notes,
            },
            "descriptors": self.descriptors.iter().map(|d| json!({
                "name": d.name, "value": d.value, "source": d.source, "confidence": d.confidence,
            })).collect::<Vec<_>>(),
            "unrecoverable": self.unrecoverable.iter().map(|u| json!({
                "property": u.property, "reason": u.reason,
            })).collect::<Vec<_>>(),
            "notes": self.notes,
            "compatible_with_origin": self.compatible_with_origin,
            "metadata_keys": self.metadata_keys,
            "summary": self.summary(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{descriptor, fingerprint, lora, safetensors::Safetensors};

    fn tiny() -> Vec<u8> {
        let tensors: [(&str, &[usize], &str, Vec<u8>); 2] = [
            ("m.lora_down.weight", &[2, 4], "F32", vec![0; 32]),
            ("m.lora_up.weight", &[8, 2], "F32", vec![0; 64]),
        ];
        let mut cursor = 0;
        let mut obj = serde_json::Map::new();
        obj.insert(
            "__metadata__".into(),
            serde_json::json!({"ss_output_name": "test-style", "tags": "anime"}),
        );
        for (n, shape, dt, b) in &tensors {
            obj.insert(
                n.to_string(),
                serde_json::json!({"dtype": dt, "shape": shape, "data_offsets": [cursor, cursor + b.len()]}),
            );
            cursor += b.len();
        }
        let text = serde_json::to_vec(&serde_json::Value::Object(obj)).unwrap();
        let mut file = (text.len() as u64).to_le_bytes().to_vec();
        file.extend_from_slice(&text);
        for (_, _, _, b) in &tensors {
            file.extend_from_slice(b);
        }
        file
    }

    fn report() -> AdapterReport {
        let file = tiny();
        let st = Safetensors::parse(&file).unwrap();
        let arch = fingerprint::identify(&st);
        let l = lora::inspect(&st, &file);
        let (d, u) = descriptor::derive(&st, &l, arch.as_ref());
        AdapterReport::from_parts(
            file.len(),
            crate::util::sha256::digest_hex(&file),
            &st,
            arch,
            l,
            d,
            u,
        )
    }

    #[test]
    fn json_keeps_the_fields_the_interface_reads() {
        let j = report().to_json();
        assert_eq!(j["ok"], true);
        assert_eq!(j["tensors"], 2);
        assert_eq!(j["rank"], 2);
        assert!(j["tags"].as_array().unwrap().iter().any(|t| t
            .as_str()
            .unwrap()
            .contains("ss_output_name")));
        assert_eq!(j["format"], "safetensors");
        assert_eq!(j["compatible_with_origin"], false);
    }

    #[test]
    fn provenance_is_present_and_stable() {
        let a = report();
        assert_eq!(a.digest.len(), 64);
        assert!(a.digest.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(a.file_bytes, tiny().len());
        let b = report();
        assert_eq!(a.digest, b.digest);
    }

    #[test]
    fn the_report_says_the_adapter_is_not_executed() {
        let j = report().to_json();
        let notes = j["notes"].as_array().unwrap();
        assert!(notes.iter().any(|n| n.as_str().unwrap().contains("no tensor was executed")));
        let u = j["unrecoverable"].as_array().unwrap();
        assert_eq!(u.len(), 5);
        assert!(j["summary"].as_str().unwrap().contains("LoRA module"));
    }
}
