//! Safetensors parsing.
//!
//! The format is a little-endian `u64` header length, a JSON header mapping
//! tensor names to `{dtype, shape, data_offsets}`, then the tensor bytes. There is
//! no magic number, so validation *is* the parser: a length that overruns the
//! file, an offset outside the data section, overlapping ranges, a byte range that
//! does not match the declared shape, or an unknown dtype are all rejected with
//! the tensor named.
//!
//! Nothing here executes or interprets weights. It produces typed byte ranges,
//! which is what every later question (is this a LoRA? which architecture?) is
//! answered from.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Dtype {
    Bool,
    U8,
    I8,
    I16,
    U16,
    F16,
    Bf16,
    I32,
    U32,
    F32,
    F64,
    I64,
    U64,
    F8E4m3,
    F8E5m2,
    Unknown(String),
}

impl Dtype {
    pub fn parse(s: &str) -> Dtype {
        match s {
            "BOOL" => Dtype::Bool,
            "U8" => Dtype::U8,
            "I8" => Dtype::I8,
            "I16" => Dtype::I16,
            "U16" => Dtype::U16,
            "F16" => Dtype::F16,
            "BF16" => Dtype::Bf16,
            "I32" => Dtype::I32,
            "U32" => Dtype::U32,
            "F32" => Dtype::F32,
            "F64" => Dtype::F64,
            "I64" => Dtype::I64,
            "U64" => Dtype::U64,
            "F8_E4M3" => Dtype::F8E4m3,
            "F8_E5M2" => Dtype::F8E5m2,
            other => Dtype::Unknown(other.to_string()),
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Dtype::Bool => "BOOL",
            Dtype::U8 => "U8",
            Dtype::I8 => "I8",
            Dtype::I16 => "I16",
            Dtype::U16 => "U16",
            Dtype::F16 => "F16",
            Dtype::Bf16 => "BF16",
            Dtype::I32 => "I32",
            Dtype::U32 => "U32",
            Dtype::F32 => "F32",
            Dtype::F64 => "F64",
            Dtype::I64 => "I64",
            Dtype::U64 => "U64",
            Dtype::F8E4m3 => "F8_E4M3",
            Dtype::F8E5m2 => "F8_E5M2",
            Dtype::Unknown(s) => s,
        }
    }

    /// Bytes per element, or `None` for a dtype this build does not know.
    pub fn itemsize(&self) -> Option<usize> {
        Some(match self {
            Dtype::Bool | Dtype::U8 | Dtype::I8 | Dtype::F8E4m3 | Dtype::F8E5m2 => 1,
            Dtype::I16 | Dtype::U16 | Dtype::F16 | Dtype::Bf16 => 2,
            Dtype::I32 | Dtype::U32 | Dtype::F32 => 4,
            Dtype::F64 | Dtype::I64 | Dtype::U64 => 8,
            Dtype::Unknown(_) => return None,
        })
    }

    /// Does this dtype carry floating-point values? Used to refuse to read a
    /// quantised or integer tensor as if it were an alpha scalar.
    pub fn is_float(&self) -> bool {
        matches!(
            self,
            Dtype::F16 | Dtype::Bf16 | Dtype::F32 | Dtype::F64 | Dtype::F8E4m3 | Dtype::F8E5m2
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TensorInfo {
    pub name: String,
    pub dtype: Dtype,
    pub shape: Vec<usize>,
    /// Byte range relative to the start of the data section.
    pub begin: usize,
    pub end: usize,
}

impl TensorInfo {
    pub fn elements(&self) -> usize {
        self.shape.iter().product()
    }

    pub fn byte_len(&self) -> usize {
        self.end.saturating_sub(self.begin)
    }

    pub fn is_scalar(&self) -> bool {
        self.shape.is_empty() || self.elements() == 1
    }

    pub fn rank(&self) -> usize {
        self.shape.len()
    }

    /// Shape as `[a, b]` for reports.
    pub fn shape_str(&self) -> String {
        format!(
            "[{}]",
            self.shape
                .iter()
                .map(|d| d.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Safetensors {
    pub header_bytes: usize,
    pub data_bytes: usize,
    pub tensors: Vec<TensorInfo>,
    pub metadata: BTreeMap<String, String>,
}

impl Safetensors {
    pub fn tensor(&self, name: &str) -> Option<&TensorInfo> {
        self.tensors.iter().find(|t| t.name == name)
    }

    /// The declared bytes of one tensor, bounds already validated.
    pub fn bytes_of<'a>(&self, file: &'a [u8], name: &str) -> Option<&'a [u8]> {
        let t = self.tensor(name)?;
        let base = 8 + self.header_bytes;
        file.get(base + t.begin..base + t.end)
    }

    pub fn total_parameters(&self) -> usize {
        self.tensors.iter().map(|t| t.elements()).sum()
    }

    /// Parse and fully validate. Every error names the tensor and the field.
    pub fn parse(file: &[u8]) -> Result<Safetensors, String> {
        if file.len() < 8 {
            return Err(format!(
                "file is {} bytes; a safetensors header needs at least 8",
                file.len()
            ));
        }
        let header_len =
            u64::from_le_bytes(file[..8].try_into().map_err(|_| "short length prefix")?) as usize;
        if header_len == 0 {
            return Err("header length is zero".into());
        }
        if header_len > file.len() - 8 {
            return Err(format!(
                "header length {header_len} overruns a {}-byte file",
                file.len()
            ));
        }
        // A header larger than this is not a model adapter, it is corruption.
        if header_len > 128 * 1024 * 1024 {
            return Err(format!("header length {header_len} is implausible"));
        }
        let header = &file[8..8 + header_len];
        let parsed: serde_json::Value = serde_json::from_slice(header)
            .map_err(|e| format!("header is not JSON: {e}"))?;
        let obj = parsed
            .as_object()
            .ok_or_else(|| "header is not a JSON object".to_string())?;

        let data_len = file.len() - 8 - header_len;
        let mut tensors: Vec<TensorInfo> = Vec::new();
        let mut metadata: BTreeMap<String, String> = BTreeMap::new();

        for (name, value) in obj {
            if name == "__metadata__" {
                if let Some(m) = value.as_object() {
                    for (k, v) in m {
                        // The spec says metadata values are strings; some writers
                        // store other scalars. Preserve them as text either way.
                        let text = match v {
                            serde_json::Value::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        metadata.insert(k.clone(), text);
                    }
                }
                continue;
            }
            let t = value
                .as_object()
                .ok_or_else(|| format!("tensor {name}: entry is not an object"))?;
            let dtype_s = t
                .get("dtype")
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("tensor {name}: missing dtype"))?;
            let dtype = Dtype::parse(dtype_s);
            let itemsize = dtype.itemsize().ok_or_else(|| {
                format!("tensor {name}: unsupported dtype {dtype_s}")
            })?;
            let shape_v = t
                .get("shape")
                .and_then(|v| v.as_array())
                .ok_or_else(|| format!("tensor {name}: missing shape"))?;
            let mut shape = Vec::with_capacity(shape_v.len());
            for d in shape_v {
                let n = d
                    .as_u64()
                    .ok_or_else(|| format!("tensor {name}: shape is not unsigned"))?;
                if n > (1u64 << 40) {
                    return Err(format!("tensor {name}: dimension {n} is implausible"));
                }
                shape.push(n as usize);
            }
            let offsets = t
                .get("data_offsets")
                .and_then(|v| v.as_array())
                .ok_or_else(|| format!("tensor {name}: missing data_offsets"))?;
            if offsets.len() != 2 {
                return Err(format!("tensor {name}: data_offsets is not a pair"));
            }
            let begin = offsets[0]
                .as_u64()
                .ok_or_else(|| format!("tensor {name}: offset is not unsigned"))?
                as usize;
            let end = offsets[1]
                .as_u64()
                .ok_or_else(|| format!("tensor {name}: offset is not unsigned"))?
                as usize;
            if end < begin {
                return Err(format!(
                    "tensor {name}: byte range {begin}..{end} is reversed"
                ));
            }
            if end > data_len {
                return Err(format!(
                    "tensor {name}: byte range {begin}..{end} overruns {data_len} data bytes"
                ));
            }
            let elements: usize = shape.iter().product();
            let expected = elements.saturating_mul(itemsize);
            if end - begin != expected {
                return Err(format!(
                    "tensor {name}: byte range {} does not match {} elements of {}",
                    end - begin,
                    elements,
                    dtype_s
                ));
            }
            tensors.push(TensorInfo {
                name: name.clone(),
                dtype,
                shape,
                begin,
                end,
            });
        }

        // Overlap check: sort by start, require each range to begin at or after
        // the previous end. Zero-length tensors are allowed and skipped.
        let mut sorted: Vec<&TensorInfo> = tensors.iter().filter(|t| t.byte_len() > 0).collect();
        sorted.sort_by_key(|t| t.begin);
        for pair in sorted.windows(2) {
            if pair[1].begin < pair[0].end {
                return Err(format!(
                    "tensor {} starts at {} inside tensor {} ({})",
                    pair[1].name, pair[1].begin, pair[0].name, pair[0].end
                ));
            }
        }

        Ok(Safetensors {
            header_bytes: header_len,
            data_bytes: data_len,
            tensors,
            metadata,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(entries: &serde_json::Value) -> Vec<u8> {
        let text = serde_json::to_vec(entries).unwrap();
        let mut out = (text.len() as u64).to_le_bytes().to_vec();
        out.extend_from_slice(&text);
        out
    }

    /// A valid two-tensor file: `a.weight` 2x3 F32 then `a.bias` 3 F16.
    fn sample(data_bytes: usize) -> Vec<u8> {
        let obj = serde_json::json!({
            "a.weight": {"dtype": "F32", "shape": [2, 3], "data_offsets": [6, 30]},
            "a.bias": {"dtype": "F16", "shape": [3], "data_offsets": [0, 6]},
        });
        let mut file = header(&obj);
        file.extend(std::iter::repeat(0u8).take(data_bytes));
        file
    }

    #[test]
    fn a_valid_file_parses_with_exact_ranges() {
        let file = sample(30);
        let st = Safetensors::parse(&file).expect("valid");
        assert_eq!(st.tensors.len(), 2);
        let a = st.tensor("a.weight").unwrap();
        assert_eq!(a.shape, vec![2, 3]);
        assert_eq!(a.dtype, Dtype::F32);
        assert_eq!(a.byte_len(), 24);
        let b = st.tensor("a.bias").unwrap();
        assert_eq!(b.byte_len(), 6);
        assert_eq!(st.total_parameters(), 9);
        assert_eq!(st.bytes_of(&file, "a.bias").unwrap().len(), 6);
    }

    #[test]
    fn a_header_that_overruns_the_file_is_rejected() {
        let mut file = sample(30);
        let huge = (file.len() as u64 + 100).to_le_bytes();
        file[..8].copy_from_slice(&huge);
        let err = Safetensors::parse(&file).unwrap_err();
        assert!(err.contains("overruns"), "{err}");
    }

    #[test]
    fn a_byte_range_past_the_data_is_rejected() {
        // Same header, but only 20 data bytes: the 24-byte weight cannot fit.
        let file = sample(20);
        let err = Safetensors::parse(&file).unwrap_err();
        assert!(err.contains("overruns"), "{err}");
    }

    #[test]
    fn overlapping_tensors_are_rejected() {
        let n = 2usize;
        let obj = serde_json::json!({
            "x": {"dtype": "U8", "shape": [4], "data_offsets": [0, 4]},
            "y": {"dtype": "U8", "shape": [4], "data_offsets": [2, 6]},
        });
        let _ = n;
        let mut file = header(&obj);
        file.extend(std::iter::repeat(0u8).take(6));
        let err = Safetensors::parse(&file).unwrap_err();
        assert!(err.contains("starts at 2 inside tensor x"), "{err}");
    }

    #[test]
    fn a_shape_that_does_not_match_its_bytes_is_rejected() {
        let obj = serde_json::json!({
            "w": {"dtype": "F32", "shape": [4], "data_offsets": [0, 4]},
        });
        let mut file = header(&obj);
        file.extend(std::iter::repeat(0u8).take(4));
        let err = Safetensors::parse(&file).unwrap_err();
        assert!(err.contains("does not match 4 elements"), "{err}");
    }

    #[test]
    fn an_unknown_dtype_is_rejected_by_name() {
        let obj = serde_json::json!({
            "w": {"dtype": "F13", "shape": [1], "data_offsets": [0, 2]},
        });
        let mut file = header(&obj);
        file.extend(std::iter::repeat(0u8).take(2));
        let err = Safetensors::parse(&file).unwrap_err();
        assert!(err.contains("unsupported dtype F13"), "{err}");
    }

    #[test]
    fn metadata_is_preserved_as_text() {
        let obj = serde_json::json!({
            "__metadata__": {"ss_base_model_version": "sdxl_base_v1-0", "steps": 1200},
            "w": {"dtype": "F16", "shape": [2], "data_offsets": [0, 4]},
        });
        let mut file = header(&obj);
        file.extend(std::iter::repeat(0u8).take(4));
        let st = Safetensors::parse(&file).unwrap();
        assert_eq!(st.metadata.get("ss_base_model_version").unwrap(), "sdxl_base_v1-0");
        assert_eq!(st.metadata.get("steps").unwrap(), "1200");
        assert_eq!(st.tensors.len(), 1);
    }

    #[test]
    fn a_file_with_no_length_prefix_is_rejected() {
        let err = Safetensors::parse(&[1, 2, 3]).unwrap_err();
        assert!(err.contains("at least 8"), "{err}");
    }
}
