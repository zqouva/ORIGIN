//! LoRA decomposition inspection.
//!
//! A LoRA adapter is a set of low-rank updates `ΔW = scale · B·A`. The file does
//! not contain `ΔW`; it contains `A` (down), `B` (up) and often an `alpha` scalar.
//! This module pairs those tensors per target module, reads rank and dimensions
//! from the declared shapes, reads `alpha` when it is present, and reports pairs
//! whose shapes contradict each other instead of guessing.
//!
//! It does not multiply the matrices. A 4-bit or bf16 adapter's delta is millions
//! of numbers whose *meaning* is a behaviour of a network ORIGIN does not run;
//! reporting its rank and scale is defensible, reconstructing a "style" from it is
//! not (see `descriptor`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::safetensors::Safetensors;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoraPair {
    /// The module key as written in the file, suffixes removed.
    pub module: String,
    /// Canonical target derived from the module key, for reporting only.
    pub target: String,
    /// Evidence: the module key the target was derived from.
    pub evidence: String,
    pub rank: usize,
    pub in_dim: usize,
    pub out_dim: usize,
    pub alpha: Option<f32>,
    /// `alpha / rank`, only when an alpha tensor was actually read.
    pub scale: Option<f32>,
    pub down: String,
    pub up: String,
    pub problems: Vec<String>,
}

impl LoraPair {
    pub fn consistent(&self) -> bool {
        self.problems.is_empty()
    }

    pub fn parameters(&self) -> usize {
        self.rank * self.in_dim + self.out_dim * self.rank
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoraInfo {
    pub pairs: Vec<LoraPair>,
    /// Tensor names that look like one half of a pair with no partner.
    pub unpaired: Vec<String>,
    pub params: usize,
    pub notes: Vec<String>,
}

impl LoraInfo {
    pub fn is_lora(&self) -> bool {
        !self.pairs.is_empty() || !self.unpaired.is_empty()
    }

    pub fn ranks(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.pairs.iter().map(|p| p.rank).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    pub fn mean_rank(&self) -> Option<f64> {
        if self.pairs.is_empty() {
            return None;
        }
        let sum: usize = self.pairs.iter().map(|p| p.rank).sum();
        Some(sum as f64 / self.pairs.len() as f64)
    }

    pub fn inconsistent(&self) -> Vec<&LoraPair> {
        self.pairs.iter().filter(|p| !p.consistent()).collect()
    }

    /// Share of adapted parameters in the most heavily adapted target. A high
    /// value says the adapter concentrates on one subsystem; it says nothing
    /// about what that subsystem draws.
    pub fn concentration(&self) -> Option<f64> {
        if self.pairs.is_empty() {
            return None;
        }
        let mut by_target: BTreeMap<&str, usize> = BTreeMap::new();
        for p in &self.pairs {
            *by_target.entry(p.target.as_str()).or_insert(0) += p.parameters();
        }
        let total: usize = self.params.max(1);
        by_target
            .values()
            .max()
            .map(|m| *m as f64 / total as f64)
    }

    pub fn targets(&self) -> Vec<String> {
        let mut set: BTreeSet<String> = BTreeSet::new();
        for p in &self.pairs {
            set.insert(p.target.clone());
        }
        set.into_iter().collect()
    }
}

enum Half {
    Down,
    Up,
}

/// Recognise the two decomposition spellings in common use, plus conv LoRA.
fn classify(name: &str) -> Option<(String, Half)> {
    for (suffix, half) in [
        (".lora_down.weight", Half::Down),
        (".lora_up.weight", Half::Up),
        (".lora_A.weight", Half::Down),
        (".lora_B.weight", Half::Up),
        (".lora_down", Half::Down),
        (".lora_up", Half::Up),
        (".lora_A.default.weight", Half::Down),
        (".lora_B.default.weight", Half::Up),
    ] {
        if let Some(module) = name.strip_suffix(suffix) {
            return Some((module.to_string(), half));
        }
    }
    None
}

fn alpha_name(module: &str) -> [String; 2] {
    [
        format!("{module}.alpha"),
        format!("{module}.lora_alpha"),
    ]
}

pub fn inspect(st: &Safetensors, file: &[u8]) -> LoraInfo {
    let mut downs: BTreeMap<String, String> = BTreeMap::new();
    let mut ups: BTreeMap<String, String> = BTreeMap::new();
    for t in &st.tensors {
        match classify(&t.name) {
            Some((module, Half::Down)) => {
                downs.insert(module, t.name.clone());
            }
            Some((module, Half::Up)) => {
                ups.insert(module, t.name.clone());
            }
            None => {}
        }
    }

    let mut pairs: Vec<LoraPair> = Vec::new();
    let modules: BTreeSet<&String> = downs.keys().chain(ups.keys()).collect();
    for module in modules {
        let down_name = downs.get(module).cloned();
        let up_name = ups.get(module).cloned();
        let (Some(down_name), Some(up_name)) = (down_name, up_name) else {
            continue;
        };
        let (Some(down), Some(up)) = (st.tensor(&down_name), st.tensor(&up_name)) else {
            continue;
        };
        let mut problems = Vec::new();
        if down.shape.len() < 2 {
            problems.push(format!("down tensor has rank {}", down.shape.len()));
        }
        if up.shape.len() < 2 {
            problems.push(format!("up tensor has rank {}", up.shape.len()));
        }
        let rank = *down.shape.first().unwrap_or(&0);
        let in_dim: usize = down.shape.iter().skip(1).product();
        let out_dim = *up.shape.first().unwrap_or(&0);
        let up_rank = *up.shape.get(1).unwrap_or(&0);
        if rank == 0 {
            problems.push("down tensor declares rank 0".into());
        }
        if up_rank != rank {
            problems.push(format!(
                "up inner dimension {up_rank} does not match rank {rank}"
            ));
        }
        if down.dtype != up.dtype {
            problems.push(format!(
                "mixed dtypes {} / {}",
                down.dtype.as_str(),
                up.dtype.as_str()
            ));
        }

        let mut alpha = None;
        for candidate in alpha_name(module) {
            if let Some(t) = st.tensor(&candidate) {
                if !t.is_scalar() {
                    problems.push(format!("alpha tensor has shape {}", t.shape_str()));
                    continue;
                }
                match read_scalar(st, file, &candidate) {
                    Some(v) => alpha = Some(v),
                    None => problems.push(format!("alpha tensor {} is unreadable", t.dtype.as_str())),
                }
            }
        }
        let scale = alpha.map(|a| a / rank.max(1) as f32);

        pairs.push(LoraPair {
            module: module.clone(),
            target: target_of(module),
            evidence: module.clone(),
            rank,
            in_dim,
            out_dim,
            alpha,
            scale,
            down: down_name,
            up: up_name,
            problems,
        });
    }
    pairs.sort_by(|a, b| a.module.cmp(&b.module));

    let paired: BTreeSet<String> = pairs
        .iter()
        .flat_map(|p| [p.down.clone(), p.up.clone()])
        .collect();
    let mut unpaired: Vec<String> = Vec::new();
    for t in &st.tensors {
        if classify(&t.name).is_some() && !paired.contains(&t.name) {
            unpaired.push(t.name.clone());
        }
    }
    unpaired.sort();

    let params = pairs.iter().map(|p| p.parameters()).sum();
    let mut notes = Vec::new();
    if !pairs.is_empty() {
        notes.push(format!(
            "{} module pair(s); ranks {:?}",
            pairs.len(),
            {
                let mut r: Vec<usize> = pairs.iter().map(|p| p.rank).collect();
                r.sort_unstable();
                r.dedup();
                r
            }
        ));
    }
    if !unpaired.is_empty() {
        notes.push(format!(
            "{} decomposition tensor(s) have no partner and were not interpreted",
            unpaired.len()
        ));
    }
    if pairs.iter().any(|p| p.scale.is_some()) {
        notes.push("alpha tensors were read; scale = alpha / rank".into());
    } else if !pairs.is_empty() {
        notes.push("no alpha tensors; scale cannot be derived from the file".into());
    }

    LoraInfo {
        pairs,
        unpaired,
        params,
        notes,
    }
}

/// Read a one-element float tensor. Only floats are accepted: an integer "alpha"
/// is not the Kohya convention and would be a misinterpretation.
pub fn read_scalar(st: &Safetensors, file: &[u8], name: &str) -> Option<f32> {
    let t = st.tensor(name)?;
    if !t.dtype.is_float() || !t.is_scalar() {
        return None;
    }
    let b = st.bytes_of(file, name)?;
    match t.dtype.as_str() {
        "F32" => Some(f32::from_le_bytes(four(b)?)),
        "F64" => Some(f64::from_le_bytes(eight(b)?) as f32),
        "F16" => Some(f16_to_f32(u16::from_le_bytes(two(b)?))),
        "BF16" => Some(f32::from_bits((u16::from_le_bytes(two(b)?) as u32) << 16)),
        _ => None,
    }
}

fn two(b: &[u8]) -> Option<[u8; 2]> {
    b.get(..2)?.try_into().ok()
}
fn four(b: &[u8]) -> Option<[u8; 4]> {
    b.get(..4)?.try_into().ok()
}
fn eight(b: &[u8]) -> Option<[u8; 8]> {
    b.get(..8)?.try_into().ok()
}

/// IEEE 754 binary16 to binary32.
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) & 1) as u32;
    let exp = ((h >> 10) & 0x1f) as u32;
    let mant = (h & 0x3ff) as u32;
    let bits = if exp == 0 {
        if mant == 0 {
            sign << 31
        } else {
            // Subnormal: renormalise.
            let mut e = 127 - 15 + 1;
            let mut m = mant;
            while m & 0x400 == 0 {
                m <<= 1;
                e -= 1;
            }
            (sign << 31) | ((e as u32) << 23) | ((m & 0x3ff) << 13)
        }
    } else if exp == 0x1f {
        (sign << 31) | (0xff << 23) | (mant << 13)
    } else {
        (sign << 31) | ((exp + 127 - 15) << 23) | (mant << 13)
    };
    f32::from_bits(bits)
}

/// Canonical target names. Purely descriptive: the module key is kept in
/// `evidence` so a reader can check the mapping.
pub fn target_of(module: &str) -> String {
    const PREFIXES: [&str; 11] = [
        "lora_unet_",
        "lora_te1_",
        "lora_te2_",
        "lora_te_",
        "model.diffusion_model.",
        "diffusion_model.",
        "base_model.model.",
        "unet.",
        "text_encoder.",
        "transformer.",
        "model.",
    ];
    let mut m = module.to_string();
    loop {
        let mut changed = false;
        for prefix in PREFIXES {
            if m.starts_with(prefix) {
                let rest = m[prefix.len()..].to_string();
                m = rest;
                changed = true;
                break;
            }
        }
        if !changed {
            break;
        }
    }
    let m = m.replace('_', ".");
    let lower = m.to_ascii_lowercase();
    let has = |s: &str| lower.contains(s);
    let part = if has("double.blocks") || has("single.blocks") || has("joint.blocks") {
        if has("img.") {
            "image_stream"
        } else if has("txt.") {
            "text_stream"
        } else {
            "transformer_block"
        }
    } else if has("attn2") || has("cross") {
        "cross_attention"
    } else if has("attn1") || has("self.attn") {
        "self_attention"
    } else if has("input.blocks") {
        "unet.input"
    } else if has("output.blocks") {
        "unet.output"
    } else if has("middle.block") {
        "unet.middle"
    } else if has("mlp") || has("feed.forward") || has("ff.") {
        "feed_forward"
    } else if has("text.model") || has("text.encoder") || has("transformer.blocks") {
        "text_encoder"
    } else if has("down.blocks") || has("up.blocks") {
        "vae"
    } else {
        "other"
    };
    let leaf = if has("to.out") || has("out.proj") || has("out.0") {
        "out"
    } else if has("to.q") || has("q.proj") || has(".q.") || m.starts_with("q.") {
        "q"
    } else if has("to.k") || has("k.proj") || has(".k.") || m.starts_with("k.") {
        "k"
    } else if has("to.v") || has("v.proj") || has(".v.") || m.starts_with("v.") {
        "v"
    } else if has("gate") || has("up.proj") || has("down.proj") {
        "ffn"
    } else {
        ""
    };
    let part = if part == "other" && !leaf.is_empty() {
        "attention"
    } else {
        part
    };
    if leaf.is_empty() {
        part.to_string()
    } else {
        format!("{part}.{leaf}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::safetensors::Safetensors;

    /// Build a safetensors buffer from (name, shape, dtype, bytes).
    fn file(tensors: &[(&str, &[usize], &str, Vec<u8>)], meta: Option<serde_json::Value>) -> Vec<u8> {
        let mut cursor = 0usize;
        let mut obj = serde_json::Map::new();
        if let Some(m) = meta {
            obj.insert("__metadata__".into(), m);
        }
        for (name, shape, dtype, bytes) in tensors {
            obj.insert(
                name.to_string(),
                serde_json::json!({
                    "dtype": dtype,
                    "shape": shape,
                    "data_offsets": [cursor, cursor + bytes.len()],
                }),
            );
            cursor += bytes.len();
        }
        let text = serde_json::to_vec(&serde_json::Value::Object(obj)).unwrap();
        let mut out = (text.len() as u64).to_le_bytes().to_vec();
        out.extend_from_slice(&text);
        for (_, _, _, bytes) in tensors {
            out.extend_from_slice(bytes);
        }
        out
    }

    fn alpha_bytes(v: f32) -> Vec<u8> {
        v.to_le_bytes().to_vec()
    }

    fn lora() -> Vec<u8> {
        file(
            &[
                (
                    "lora_unet_down_blocks_0_attn2_to_k.lora_down.weight",
                    &[8, 64],
                    "F16",
                    vec![0u8; 8 * 64 * 2],
                ),
                (
                    "lora_unet_down_blocks_0_attn2_to_k.lora_up.weight",
                    &[128, 8],
                    "F16",
                    vec![0u8; 128 * 8 * 2],
                ),
                (
                    "lora_unet_down_blocks_0_attn2_to_k.alpha",
                    &[],
                    "F32",
                    alpha_bytes(8.0),
                ),
            ],
            None,
        )
    }

    #[test]
    fn distinct_modules_do_not_collide() {
        let f = file(
            &[
                ("lora_unet_a.lora_down.weight", &[4, 8], "F16", vec![0; 64]),
                ("lora_unet_a.lora_up.weight", &[16, 4], "F16", vec![0; 128]),
                ("lora_unet_b.lora_down.weight", &[2, 8], "F16", vec![0; 32]),
                ("lora_unet_b.lora_up.weight", &[16, 2], "F16", vec![0; 64]),
            ],
            None,
        );
        let st = Safetensors::parse(&f).unwrap();
        let info = inspect(&st, &f);
        assert_eq!(info.pairs.len(), 2);
        assert_eq!(info.ranks(), vec![2, 4]);
    }

    #[test]
    fn rank_and_scale_come_from_the_file() {
        let f = lora();
        let st = Safetensors::parse(&f).unwrap();
        let info = inspect(&st, &f);
        assert_eq!(info.pairs.len(), 1, "{:?}", info);
        let p = &info.pairs[0];
        assert_eq!(p.rank, 8);
        assert_eq!(p.in_dim, 64);
        assert_eq!(p.out_dim, 128);
        assert_eq!(p.alpha, Some(8.0));
        assert_eq!(p.scale, Some(1.0));
        assert!(p.consistent(), "{:?}", p.problems);
        assert_eq!(p.target, "cross_attention.k");
        assert_eq!(p.parameters(), 8 * 64 + 128 * 8);
    }

    #[test]
    fn an_inconsistent_pair_is_reported_not_dropped() {
        let f = file(
            &[
                ("x.lora_down.weight", &[8, 16], "F32", vec![0; 8 * 16 * 4]),
                ("x.lora_up.weight", &[32, 5], "F32", vec![0; 32 * 5 * 4]),
            ],
            None,
        );
        let st = Safetensors::parse(&f).unwrap();
        let info = inspect(&st, &f);
        assert_eq!(info.pairs.len(), 1);
        assert!(!info.pairs[0].consistent());
        assert!(info.pairs[0].problems.iter().any(|p| p.contains("does not match rank 8")));
        assert_eq!(info.inconsistent().len(), 1);
    }

    #[test]
    fn a_half_pair_is_listed_as_unpaired() {
        let f = file(
            &[("y.lora_down.weight", &[4, 4], "F32", vec![0; 64])],
            None,
        );
        let st = Safetensors::parse(&f).unwrap();
        let info = inspect(&st, &f);
        assert!(info.pairs.is_empty());
        assert_eq!(info.unpaired, vec!["y.lora_down.weight".to_string()]);
    }

    #[test]
    fn peft_naming_is_recognised() {
        let f = file(
            &[
                ("base_model.model.q_proj.lora_A.weight", &[4, 16], "F32", vec![0; 256]),
                ("base_model.model.q_proj.lora_B.weight", &[16, 4], "F32", vec![0; 256]),
            ],
            None,
        );
        let st = Safetensors::parse(&f).unwrap();
        let info = inspect(&st, &f);
        assert_eq!(info.pairs.len(), 1);
        assert_eq!(info.pairs[0].target, "attention.q");
        assert!(info.pairs[0].alpha.is_none());
        assert!(info.pairs[0].scale.is_none());
    }

    #[test]
    fn f16_scalars_decode() {
        assert_eq!(f16_to_f32(0x3c00), 1.0);
        assert_eq!(f16_to_f32(0x4000), 2.0);
        assert_eq!(f16_to_f32(0x0000), 0.0);
        assert!((f16_to_f32(0x3555) - 0.33325).abs() < 1e-4);
        assert!(f16_to_f32(0xbc00) < 0.0);
    }

    #[test]
    fn target_names_are_derived_from_module_keys() {
        assert_eq!(target_of("lora_unet_down_blocks_1_attn2_to_v"), "cross_attention.v");
        assert_eq!(target_of("model.diffusion_model.double_blocks.0.img_attn.q_proj"), "image_stream.q");
        assert_eq!(target_of("text_encoder.text_model.encoder.layers.0.mlp.fc1"), "feed_forward");
        assert_eq!(target_of("lora_te_text_model_encoder_layers_0_mlp_fc1"), "feed_forward");
        assert_eq!(target_of("something_unrecognised"), "other");
    }

    #[test]
    fn a_plain_checkpoint_is_not_reported_as_a_lora() {
        let f = file(
            &[("model.weight", &[4, 4], "F32", vec![0; 64])],
            None,
        );
        let st = Safetensors::parse(&f).unwrap();
        let info = inspect(&st, &f);
        assert!(!info.is_lora());
        assert!(info.pairs.is_empty());
        assert!(info.mean_rank().is_none());
    }
}
