//! Architecture fingerprinting from tensor names and metadata.
//!
//! This is inference from evidence, and it is reported as inference. There is no
//! model zoo and no lookup of known hashes: the function names the tensor-name
//! families it found, counts the blocks it can count, and states a confidence.
//! When the evidence is ambiguous it returns `None` rather than the most popular
//! guess.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::safetensors::Safetensors;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Architecture {
    /// A descriptive family, phrased as "consistent with …" in prose.
    pub family: String,
    /// How much evidence supports the family, `0..1`. Not a probability.
    pub confidence: f32,
    /// The exact tensor-name markers that were matched.
    pub evidence: Vec<String>,
    /// Named block families with the number of distinct indices found.
    pub blocks: Vec<(String, usize)>,
    pub base_model: Option<String>,
    /// Subsystems this file appears to adapt: `diffusion`, `text_encoder`, `vae`.
    pub components: Vec<String>,
}

/// Tensor-name prefixes/markers, with the count of distinct block indices.
fn block_families(st: &Safetensors) -> Vec<(String, usize)> {
    let families = [
        "double_blocks",
        "single_blocks",
        "joint_blocks",
        "input_blocks",
        "output_blocks",
        "transformer_blocks",
        "down_blocks",
        "up_blocks",
        "res_blocks",
        "attn_blocks",
    ];
    let mut out = Vec::new();
    for family in families {
        let mut indices: BTreeSet<u64> = BTreeSet::new();
        for t in &st.tensors {
            // Both `double_blocks.3.` (diffusers/Flux) and
            // `lora_unet_double_blocks_3_` (Kohya) spellings.
            for needle in [format!("{family}."), format!("{family}_")] {
                if let Some(pos) = t.name.find(&needle) {
                    let rest = &t.name[pos + needle.len()..];
                    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if let Ok(i) = digits.parse::<u64>() {
                        indices.insert(i);
                    }
                }
            }
        }
        if !indices.is_empty() {
            out.push((family.to_string(), indices.len()));
        }
    }
    out
}

fn has(st: &Safetensors, needle: &str) -> bool {
    st.tensors.iter().any(|t| t.name.contains(needle))
}

pub fn identify(st: &Safetensors) -> Option<Architecture> {
    let blocks = block_families(st);
    let names: Vec<&str> = st.tensors.iter().map(|t| t.name.as_str()).collect();
    let mut evidence: Vec<String> = Vec::new();
    let mut components: Vec<String> = Vec::new();

    let mut family: Option<&str> = None;

    let double = blocks.iter().find(|(n, _)| n == "double_blocks").map(|(_, c)| *c);
    let single = blocks.iter().find(|(n, _)| n == "single_blocks").map(|(_, c)| *c);
    let joint = blocks.iter().find(|(n, _)| n == "joint_blocks").map(|(_, c)| *c);
    let input = blocks.iter().find(|(n, _)| n == "input_blocks").map(|(_, c)| *c);
    let output = blocks.iter().find(|(n, _)| n == "output_blocks").map(|(_, c)| *c);

    if let (Some(d), Some(s)) = (double, single) {
        family = Some("diffusion transformer with double and single stream blocks (Flux-style)");
        evidence.push(format!("double_blocks x{d}"));
        evidence.push(format!("single_blocks x{s}"));
        components.push("diffusion".into());
    } else if let Some(j) = joint {
        family = Some("diffusion transformer with joint blocks (SD3/MMDiT-style)");
        evidence.push(format!("joint_blocks x{j}"));
        components.push("diffusion".into());
    } else if let (Some(i), Some(o)) = (input, output) {
        family = Some("UNet with input/output block stacks (SD 1.x / SDXL family)");
        evidence.push(format!("input_blocks x{i}"));
        evidence.push(format!("output_blocks x{o}"));
        components.push("diffusion".into());
    } else if has(st, "transformer_blocks") && (has(st, "text_model") || has(st, "lora_te")) {
        family = Some("text-encoder transformer adapter");
        evidence.push("transformer_blocks with text-encoder names".into());
        components.push("text_encoder".into());
    } else if has(st, "down_blocks") && has(st, "up_blocks") {
        family = Some("convolutional autoencoder (VAE-style)");
        evidence.push("down_blocks + up_blocks".into());
        components.push("vae".into());
    } else if names.iter().any(|n| n.starts_with("lora_unet_")) {
        family = Some("LoRA adapter for a UNet (block layout not recognised)");
        evidence.push("lora_unet_ prefix".into());
        components.push("diffusion".into());
    }

    let family = family?;

    if !components.iter().any(|c| c == "text_encoder") && has(st, "text_model") {
        components.push("text_encoder".into());
        evidence.push("text_model tensors".into());
    }
    if !components.iter().any(|c| c == "vae") && (has(st, "vae") || has(st, "first_stage_model")) {
        components.push("vae".into());
        evidence.push("vae tensors".into());
    }
    if has(st, "lora_te") && !components.iter().any(|c| c == "text_encoder") {
        components.push("text_encoder".into());
        evidence.push("lora_te_ prefix".into());
    }

    let base_model = ["ss_base_model_version", "ss_sd_model_name", "modelspec.architecture", "base_model"]
        .iter()
        .find_map(|k| st.metadata.get(*k).cloned());

    let confidence = {
        let mut c = 0.25 + 0.15 * evidence.len() as f32;
        if base_model.is_some() {
            c += 0.15;
        }
        c.min(0.9)
    };

    Some(Architecture {
        family: family.to_string(),
        confidence,
        evidence,
        blocks,
        base_model,
        components,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::safetensors::Safetensors;

    fn st(names: &[&str], meta: &[(&str, &str)]) -> Safetensors {
        let mut cursor = 0usize;
        let mut obj = serde_json::Map::new();
        if !meta.is_empty() {
            let m: serde_json::Map<String, serde_json::Value> = meta
                .iter()
                .map(|(k, v)| (k.to_string(), serde_json::json!(v)))
                .collect();
            obj.insert("__metadata__".into(), serde_json::Value::Object(m));
        }
        for n in names.iter() {
            obj.insert(
                n.to_string(),
                serde_json::json!({"dtype": "U8", "shape": [1], "data_offsets": [cursor, cursor + 1]}),
            );
            cursor += 1;
        }
        let text = serde_json::to_vec(&serde_json::Value::Object(obj)).unwrap();
        let mut file = (text.len() as u64).to_le_bytes().to_vec();
        file.extend_from_slice(&text);
        file.extend(std::iter::repeat(0u8).take(cursor));
        Safetensors::parse(&file).unwrap()
    }

    #[test]
    fn a_unet_adapter_is_named_from_its_block_layout() {
        let s = st(
            &[
                "lora_unet_input_blocks_4_1_transformer_blocks_0_attn1_to_q.lora_down.weight",
                "lora_unet_input_blocks_5_1_transformer_blocks_1_attn1_to_q.lora_down.weight",
                "lora_unet_output_blocks_3_1_transformer_blocks_0_attn1_to_k.lora_down.weight",
            ],
            &[("ss_base_model_version", "sdxl_base_v1-0")],
        );
        let a = identify(&s).expect("a unet layout must be identified");
        assert!(a.family.contains("UNet"), "{}", a.family);
        assert_eq!(a.base_model.as_deref(), Some("sdxl_base_v1-0"));
        assert!(a.confidence > 0.5 && a.confidence <= 0.9);
        assert!(a.evidence.iter().any(|e| e.contains("input_blocks")));
        assert!(a.components.contains(&"diffusion".to_string()));
    }

    #[test]
    fn flux_layout_is_distinguished_from_sd3() {
        let flux = st(
            &[
                "double_blocks.0.img_attn.q_proj.lora_A.weight",
                "double_blocks.18.img_attn.q_proj.lora_A.weight",
                "single_blocks.5.linear1.lora_A.weight",
            ],
            &[],
        );
        let a = identify(&flux).unwrap();
        assert!(a.family.contains("double and single"), "{}", a.family);
        assert!(a.blocks.iter().any(|(n, c)| n == "double_blocks" && *c == 2));

        let sd3 = st(&["joint_blocks.3.x_block.attn.q_proj.lora_A.weight"], &[]);
        let b = identify(&sd3).unwrap();
        assert!(b.family.contains("joint blocks"), "{}", b.family);
    }

    #[test]
    fn no_recognisable_evidence_returns_none() {
        let s = st(&["some_random.weight", "other.bias"], &[]);
        assert!(identify(&s).is_none());
    }

    #[test]
    fn block_counts_are_distinct_indices_not_tensor_counts() {
        let s = st(
            &[
                "double_blocks.0.a",
                "double_blocks.0.b",
                "double_blocks.1.a",
                "single_blocks.0.a",
            ],
            &[],
        );
        let a = identify(&s).unwrap();
        let d = a.blocks.iter().find(|(n, _)| n == "double_blocks").unwrap();
        assert_eq!(d.1, 2);
    }
}
