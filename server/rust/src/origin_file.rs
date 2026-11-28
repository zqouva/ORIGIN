//! The `.origin` container.
//!
//! A single file that says what it is: the kind byte names the ORIGIN product
//! (a baked style, a finished render, an expanded canvas, a multi-style pack),
//! and the manifest carries who made it and what may be done with it.
//!
//! Layout (little endian):
//!
//! ```text
//!   0   6   magic "ORIGIN"
//!   6   1   kind       'S' style  'R' render  'C' canvas  'P' pack
//!   7   1   version    1
//!   8   1   flags      bit 0: commercial use permitted
//!   9   1   reserved   0
//!  10   4   manifest length, u32
//!  14   4   payload length,  u32
//!  18   ..  manifest, UTF-8 JSON
//!   ..  ..  payload
//! ```
//!
//! The payload is data only. Nothing in this format is executable: a style is
//! 1100 fixed bytes of float statistics, and the image kinds are PNG. An
//! unknown kind, an impossible length or a bad version is refused, never guessed
//! at, so a file cannot smuggle something else through by claiming to be ORIGIN.

use serde::{Deserialize, Serialize};

pub const MAGIC: [u8; 6] = *b"ORIGIN";
pub const VERSION: u8 = 1;
pub const HEADER_LEN: usize = 18;
pub const STYLE_PAYLOAD_LEN: usize = 1100;
const MAX_MANIFEST: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Style,
    Render,
    Canvas,
    Pack,
}

impl Kind {
    pub fn code(self) -> u8 {
        match self {
            Kind::Style => b'S',
            Kind::Render => b'R',
            Kind::Canvas => b'C',
            Kind::Pack => b'P',
        }
    }

    pub fn from_code(b: u8) -> Option<Kind> {
        match b {
            b'S' => Some(Kind::Style),
            b'R' => Some(Kind::Render),
            b'C' => Some(Kind::Canvas),
            b'P' => Some(Kind::Pack),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Style => "style",
            Kind::Render => "render",
            Kind::Canvas => "canvas",
            Kind::Pack => "pack",
        }
    }

    /// What a person is looking at, once the file has said what it is.
    pub fn product(self) -> &'static str {
        match self {
            Kind::Style => "ORIGIN baked style",
            Kind::Render => "ORIGIN render",
            Kind::Canvas => "ORIGIN expanded canvas",
            Kind::Pack => "ORIGIN style pack",
        }
    }

    fn payload_ok(self, len: usize) -> bool {
        match self {
            // A style is a fixed-size record; anything else is a corrupt file.
            Kind::Style => len == STYLE_PAYLOAD_LEN,
            // Image kinds carry PNG, and a pack carries more files.
            _ => len > 0,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub created: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub attribution: bool,
    #[serde(default)]
    pub commercial: bool,
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default)]
    pub abi: Option<i32>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Clone, Debug)]
pub struct OriginFile {
    pub kind: Kind,
    pub version: u8,
    pub manifest: Manifest,
    pub payload: Vec<u8>,
}

/// Exactly the numbers `origin_style_bake` produces, byte for byte.
#[derive(Clone, Debug)]
pub struct StyleStats {
    pub bake_version: i32,
    pub chroma_cdf: [f32; 256],
    pub mean_l: f32,
    pub std_l: f32,
    pub mean_hue: f32,
    pub colourfulness: f32,
    pub detail_std: f32,
    pub swatch_count: i32,
    pub swatches: [u8; 48],
}

impl Default for StyleStats {
    fn default() -> Self {
        StyleStats {
            bake_version: 0,
            chroma_cdf: [0.0; 256],
            mean_l: 0.0,
            std_l: 0.0,
            mean_hue: 0.0,
            colourfulness: 0.0,
            detail_std: 0.0,
            swatch_count: 0,
            swatches: [0; 48],
        }
    }
}

impl StyleStats {
    pub fn to_payload(&self) -> Vec<u8> {
        let mut p = Vec::with_capacity(STYLE_PAYLOAD_LEN);
        p.extend_from_slice(&self.bake_version.to_le_bytes());
        for v in self.chroma_cdf.iter() {
            p.extend_from_slice(&v.to_le_bytes());
        }
        for v in [self.mean_l, self.std_l, self.mean_hue, self.colourfulness, self.detail_std] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p.extend_from_slice(&self.swatch_count.to_le_bytes());
        p.extend_from_slice(&self.swatches);
        debug_assert_eq!(p.len(), STYLE_PAYLOAD_LEN);
        p
    }

    pub fn from_payload(b: &[u8]) -> Result<StyleStats, String> {
        if b.len() != STYLE_PAYLOAD_LEN {
            return Err(format!(
                "style payload is {} bytes, expected {STYLE_PAYLOAD_LEN}",
                b.len()
            ));
        }
        let i32_at = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let f32_at = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let mut s = StyleStats { bake_version: i32_at(0), ..Default::default() };
        for i in 0..256 {
            s.chroma_cdf[i] = f32_at(4 + i * 4);
        }
        s.mean_l = f32_at(1028);
        s.std_l = f32_at(1032);
        s.mean_hue = f32_at(1036);
        s.colourfulness = f32_at(1040);
        s.detail_std = f32_at(1044);
        s.swatch_count = i32_at(1048);
        s.swatches.copy_from_slice(&b[1052..1100]);
        if !(0..=16).contains(&s.swatch_count) {
            return Err(format!("swatch count {} out of range", s.swatch_count));
        }
        for (i, v) in s.chroma_cdf.iter().enumerate() {
            if !v.is_finite() || *v < 0.0 || *v > 1.0 {
                return Err(format!("chroma CDF bin {i} is not a probability"));
            }
        }
        // A CDF that decreases is not a distribution.
        for i in 1..256 {
            if s.chroma_cdf[i] + 1e-6 < s.chroma_cdf[i - 1] {
                return Err(format!("chroma CDF decreases at bin {i}"));
            }
        }
        Ok(s)
    }

    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({
            "mean_l": self.mean_l,
            "std_l": self.std_l,
            "mean_hue": self.mean_hue,
            "colourfulness": self.colourfulness,
            "detail_std": self.detail_std,
            "swatches": self.swatch_count,
            "bake_version": self.bake_version,
        })
    }
}

pub fn encode(kind: Kind, manifest: &Manifest, payload: &[u8]) -> Result<Vec<u8>, String> {
    if !kind.payload_ok(payload.len()) {
        return Err(format!("{} bytes is not a valid {} payload", payload.len(), kind.name()));
    }
    let m = serde_json::to_vec(manifest).map_err(|e| format!("manifest: {e}"))?;
    if m.len() > MAX_MANIFEST {
        return Err("manifest too large".into());
    }
    let mut out = Vec::with_capacity(HEADER_LEN + m.len() + payload.len());
    out.extend_from_slice(&MAGIC);
    out.push(kind.code());
    out.push(VERSION);
    out.push(if manifest.commercial { 1 } else { 0 });
    out.push(0);
    out.extend_from_slice(&(m.len() as u32).to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&m);
    out.extend_from_slice(payload);
    Ok(out)
}

pub fn is_origin(bytes: &[u8]) -> bool {
    bytes.len() >= HEADER_LEN && bytes[0..6] == MAGIC
}

pub fn decode(bytes: &[u8]) -> Result<OriginFile, String> {
    if bytes.len() < HEADER_LEN {
        return Err("file is too short to be an ORIGIN file".into());
    }
    if bytes[0..6] != MAGIC {
        return Err("not an ORIGIN file (magic bytes do not match)".into());
    }
    let kind = Kind::from_code(bytes[6])
        .ok_or_else(|| format!("unknown ORIGIN product code 0x{:02x}", bytes[6]))?;
    let version = bytes[7];
    if version != VERSION {
        return Err(format!(
            "ORIGIN format version {version} is not supported (this build reads {VERSION})"
        ));
    }
    let ml = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]) as usize;
    let pl = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]) as usize;
    if ml > MAX_MANIFEST {
        return Err("manifest length is impossible".into());
    }
    let need = HEADER_LEN + ml + pl;
    if bytes.len() != need {
        return Err(format!(
            "file is {} bytes but its header describes {need} — truncated or padded",
            bytes.len()
        ));
    }
    let manifest: Manifest =
        serde_json::from_slice(&bytes[HEADER_LEN..HEADER_LEN + ml]).map_err(|e| format!("manifest: {e}"))?;
    let payload = bytes[HEADER_LEN + ml..].to_vec();
    if !kind.payload_ok(payload.len()) {
        return Err(format!("{} bytes is not a valid {} payload", payload.len(), kind.name()));
    }
    // The commercial flag exists in both places; a disagreement means the file
    // was edited by hand, so refuse rather than pick one.
    let flag = bytes[8] & 1 == 1;
    if flag != manifest.commercial {
        return Err("header and manifest disagree about commercial use".into());
    }
    Ok(OriginFile { kind, version, manifest, payload })
}

/// Read the manifest without trusting the payload: used to answer "what is
/// this?" before anything is rendered.
pub fn describe(bytes: &[u8]) -> Result<serde_json::Value, String> {
    let f = decode(bytes)?;
    let style = if f.kind == Kind::Style {
        StyleStats::from_payload(&f.payload).ok().map(|s| s.summary())
    } else {
        None
    };
    let mut out = serde_json::json!({
        "product": f.kind.product(),
        "kind": f.kind.name(),
        "version": f.version,
        "bytes": bytes.len(),
        "manifest": f.manifest,
        "style": style,
    });
    if f.kind != Kind::Style {
        out["payload_bytes"] = serde_json::json!(f.payload.len());
        out["payload_png"] = serde_json::json!(
            f.payload.len() > 8 && f.payload[0..4] == [0x89, b'P', b'N', b'G']
        );
    }
    Ok(out)
}

// ------------------------------------------------------------------ LoRA ----

#[derive(Debug, Serialize)]
pub struct LoraInfo {
    pub tensors: usize,
    pub header_bytes: usize,
    pub base_model: Option<String>,
    pub rank: Option<u32>,
    pub alpha: Option<f32>,
    pub metadata: Vec<String>,
}

/// Read a `.safetensors` header — the length-prefixed JSON at the front of the
/// file — and nothing else. No tensor data is read, parsed as numeric, or run.
pub fn read_safetensors(bytes: &[u8]) -> Result<LoraInfo, String> {
    if bytes.len() < 9 {
        return Err("file is too short to be safetensors".into());
    }
    let n = u64::from_le_bytes(bytes[0..8].try_into().unwrap()) as usize;
    if n == 0 || n > 100 * 1024 * 1024 || 8 + n > bytes.len() {
        return Err("safetensors header length is impossible".into());
    }
    let header: serde_json::Value =
        serde_json::from_slice(&bytes[8..8 + n]).map_err(|e| format!("safetensors header: {e}"))?;
    let obj = header.as_object().ok_or("safetensors header is not an object")?;

    let mut tensors = 0usize;
    let mut rank: Option<u32> = None;
    let mut alpha: Option<f32> = None;
    for (k, v) in obj.iter() {
        if k == "__metadata__" {
            continue;
        }
        tensors += 1;
        if rank.is_none() {
            if let Some(shape) = v.get("shape").and_then(|s| s.as_array()) {
                // LoRA A/B matrices are 2-D: [rank, in] or [out, rank].
                if shape.len() == 2 {
                    let dims: Vec<u64> = shape.iter().filter_map(|d| d.as_u64()).collect();
                    if dims.len() == 2 {
                        let r = dims[0].min(dims[1]);
                        if (1..=512).contains(&r) {
                            rank = Some(r as u32);
                        }
                    }
                }
            }
        }
    }

    let mut metadata = Vec::new();
    let mut base_model = None;
    if let Some(m) = obj.get("__metadata__").and_then(|m| m.as_object()) {
        for (k, v) in m.iter() {
            metadata.push(k.clone());
            let s = v.as_str().unwrap_or_default();
            if base_model.is_none() && (k.contains("base_model") || k == "ss_sd_model_name") {
                base_model = Some(s.to_string());
            }
            if alpha.is_none() && k == "ss_network_alpha" {
                alpha = s.parse::<f32>().ok();
            }
        }
    }
    metadata.sort();
    Ok(LoraInfo { tensors, header_bytes: n, base_model, rank, alpha, metadata })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style_file() -> Vec<u8> {
        let mut st = StyleStats { bake_version: 1234, swatch_count: 2, ..Default::default() };
        for i in 0..256 {
            st.chroma_cdf[i] = i as f32 / 255.0;
        }
        st.swatches[0..6].copy_from_slice(&[10, 20, 30, 200, 100, 50]);
        let m = Manifest {
            name: "strawberry tea".into(),
            author: Some("someone".into()),
            commercial: true,
            ..Default::default()
        };
        encode(Kind::Style, &m, &st.to_payload()).unwrap()
    }

    #[test]
    fn style_roundtrip_says_what_it_is() {
        let f = style_file();
        let d = describe(&f).unwrap();
        assert_eq!(d["kind"], "style");
        assert_eq!(d["product"], "ORIGIN baked style");
        let st = StyleStats::from_payload(&decode(&f).unwrap().payload).unwrap();
        assert_eq!(st.swatch_count, 2);
        assert!((st.chroma_cdf[255] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn rejects_foreign_and_broken_files() {
        assert!(decode(b"not an origin file at all").is_err());
        let mut f = style_file();
        f[6] = b'X';
        assert!(decode(&f).unwrap_err().contains("product code"));
        let mut f = style_file();
        f.truncate(f.len() - 1);
        assert!(decode(&f).unwrap_err().contains("truncated"));
        let mut f = style_file();
        f[8] ^= 1; // flip the commercial flag only
        assert!(decode(&f).unwrap_err().contains("commercial"));
    }

    #[test]
    fn rejects_a_bad_cdf() {
        let mut st = StyleStats::default();
        for i in 0..256 {
            st.chroma_cdf[i] = 0.5;
        }
        st.chroma_cdf[200] = 0.1;
        assert!(StyleStats::from_payload(&st.to_payload()).is_err());
    }

    #[test]
    fn reads_a_safetensors_header() {
        let header = r#"{"__metadata__":{"ss_base_model_version":"sdxl_base_v1-0"},"lora_unet_x.lora_down.weight":{"dtype":"F16","shape":[8,64],"data_offsets":[0,1024]},"lora_unet_x.lora_up.weight":{"dtype":"F16","shape":[64,8],"data_offsets":[1024,2048]}}"#;
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(header.as_bytes());
        bytes.extend_from_slice(&[0u8; 2048]);
        let info = read_safetensors(&bytes).unwrap();
        assert_eq!(info.tensors, 2);
        assert_eq!(info.rank, Some(8));
        assert_eq!(info.base_model.as_deref(), Some("sdxl_base_v1-0"));
    }
}
