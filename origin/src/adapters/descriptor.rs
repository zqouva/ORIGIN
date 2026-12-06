//! What an adapter can honestly contribute to ORIGIN.
//!
//! A LoRA file contains low-rank matrices for a network ORIGIN does not run. Its
//! *function* — which colours it favours, what it does to line weight, how it
//! changes composition — is not stored in the file in any form ORIGIN can execute.
//! What is stored is measurable: rank, target modules, scale, parameter
//! distribution, dtype. Those are reported as descriptors with a source and a
//! confidence.
//!
//! The `unrecoverable` list is part of the output, not a footnote. It exists so a
//! reader cannot mistake "16 style descriptors" for "the LoRA is active".

use serde::{Deserialize, Serialize};

use super::fingerprint::Architecture;
use super::lora::LoraInfo;
use super::safetensors::Safetensors;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Descriptor {
    pub name: String,
    pub value: f64,
    /// The exact measurement the value came from.
    pub source: String,
    pub confidence: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unrecoverable {
    pub property: String,
    pub reason: String,
}

/// The five properties that must always be reported as unrecoverable, whether or
/// not the file is a LoRA. Keeping the list fixed stops a later scan from
/// accidentally "finding" one of them.
pub fn unrecoverable() -> Vec<Unrecoverable> {
    vec![
        Unrecoverable {
            property: "visual style semantics".into(),
            reason: "the adapter stores weight deltas, not a description of a look; \
                     any style word would be invented by the reader, not read from the file"
                .into(),
        },
        Unrecoverable {
            property: "colour palette".into(),
            reason: "colour is produced by the adapted network's output, which ORIGIN does not run; \
                     no tensor in the file is a palette"
                .into(),
        },
        Unrecoverable {
            property: "composition rules".into(),
            reason: "composition is a behaviour of inference; rank and target modules say where \
                     adaptation happened, not what it arranges"
                .into(),
        },
        Unrecoverable {
            property: "prompt behaviour".into(),
            reason: "trigger words and prompt sensitivity live in training text and inference, \
                     not in the delta tensors"
                .into(),
        },
        Unrecoverable {
            property: "weights as drawing rules".into(),
            reason: "a matrix is not a construction procedure; converting one into ORIGIN's \
                     structural operators would be a reinterpretation with no fidelity claim"
                .into(),
        },
    ]
}

pub fn derive(
    st: &Safetensors,
    lora: &LoraInfo,
    arch: Option<&Architecture>,
) -> (Vec<Descriptor>, Vec<Unrecoverable>) {
    let mut out: Vec<Descriptor> = Vec::new();
    let measured = |name: &str, value: f64, source: String| Descriptor {
        name: name.into(),
        value,
        source,
        confidence: 0.99,
    };

    out.push(measured(
        "adapter.tensors",
        st.tensors.len() as f64,
        "count of typed tensor entries in the header".into(),
    ));
    out.push(measured(
        "adapter.parameters",
        st.total_parameters() as f64,
        "sum of declared shapes".into(),
    ));

    if let Some(r) = lora.mean_rank() {
        out.push(measured(
            "lora.rank_mean",
            r,
            "mean rank over paired down/up tensors".into(),
        ));
        let ranks = lora.ranks();
        out.push(measured(
            "lora.rank_min",
            *ranks.first().unwrap_or(&0) as f64,
            "minimum declared rank".into(),
        ));
        out.push(measured(
            "lora.rank_max",
            *ranks.last().unwrap_or(&0) as f64,
            "maximum declared rank".into(),
        ));
        out.push(measured(
            "lora.modules",
            lora.pairs.len() as f64,
            "paired decomposition tensors".into(),
        ));
        out.push(measured(
            "lora.parameters",
            lora.params as f64,
            "sum of rank x in + out x rank over pairs".into(),
        ));
    }
    if let Some(c) = lora.concentration() {
        out.push(Descriptor {
            name: "lora.target_concentration".into(),
            value: c,
            source: "share of adapted parameters in the most adapted target".into(),
            confidence: 0.95,
        });
    }
    let scales: Vec<f32> = lora.pairs.iter().filter_map(|p| p.scale).collect();
    if !scales.is_empty() {
        let mean = scales.iter().map(|v| *v as f64).sum::<f64>() / scales.len() as f64;
        out.push(Descriptor {
            name: "lora.scale_mean".into(),
            value: mean,
            source: "mean alpha / rank over pairs that declare alpha".into(),
            confidence: 0.99,
        });
    }
    let targets = lora.targets();
    if !targets.is_empty() {
        // One descriptor per target would be unbounded; record the count and the
        // share of the largest target instead.
        out.push(measured(
            "lora.target_kinds",
            targets.len() as f64,
            format!("distinct canonical targets, e.g. {}", targets.join(", ")),
        ));
    }
    if let Some(a) = arch {
        out.push(Descriptor {
            name: "architecture.confidence".into(),
            value: a.confidence as f64,
            source: format!("tensor-name evidence: {}", a.evidence.join("; ")),
            confidence: 0.8,
        });
        out.push(measured(
            "architecture.block_families",
            a.blocks.len() as f64,
            "counted block families in tensor names".into(),
        ));
    }
    (out, unrecoverable())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::lora::inspect;
    use crate::adapters::safetensors::Safetensors;

    fn synth() -> Vec<u8> {
        let tensors: [(&str, &[usize], &str, Vec<u8>); 3] = [
            (
                "lora_unet_down_blocks_0_attn2_to_k.lora_down.weight",
                &[4, 8],
                "F32",
                vec![0; 4 * 8 * 4],
            ),
            (
                "lora_unet_down_blocks_0_attn2_to_k.lora_up.weight",
                &[16, 4],
                "F32",
                vec![0; 16 * 4 * 4],
            ),
            (
                "lora_unet_down_blocks_0_attn2_to_k.alpha",
                &[],
                "F32",
                2.0f32.to_le_bytes().to_vec(),
            ),
        ];
        let mut cursor = 0;
        let mut obj = serde_json::Map::new();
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

    #[test]
    fn descriptors_are_measurements_with_sources() {
        let file = synth();
        let st = Safetensors::parse(&file).unwrap();
        let lora = inspect(&st, &file);
        let arch = crate::adapters::fingerprint::identify(&st);
        let (d, u) = derive(&st, &lora, arch.as_ref());
        assert!(d.iter().all(|x| !x.source.is_empty()));
        let rank = d.iter().find(|x| x.name == "lora.rank_mean").unwrap();
        assert_eq!(rank.value, 4.0);
        let scale = d.iter().find(|x| x.name == "lora.scale_mean").unwrap();
        assert!((scale.value - 0.5).abs() < 1e-9);
        assert!(d.iter().any(|x| x.name == "lora.modules" && x.value == 1.0));
        assert_eq!(u.len(), 5);
    }

    #[test]
    fn the_unrecoverable_list_always_names_the_five_properties() {
        let u = unrecoverable();
        let names: Vec<&str> = u.iter().map(|x| x.property.as_str()).collect();
        for required in [
            "visual style semantics",
            "colour palette",
            "composition rules",
            "prompt behaviour",
            "weights as drawing rules",
        ] {
            assert!(names.contains(&required), "missing {required}");
        }
    }

    #[test]
    fn no_descriptor_is_a_colour_or_a_style_word() {
        let file = synth();
        let st = Safetensors::parse(&file).unwrap();
        let lora = inspect(&st, &file);
        let (d, _) = derive(&st, &lora, None);
        for x in &d {
            assert!(
                !x.name.contains("colour") && !x.name.contains("palette") && !x.name.contains("style."),
                "descriptor {} claims appearance",
                x.name
            );
            assert!(x.value.is_finite());
        }
    }
}
