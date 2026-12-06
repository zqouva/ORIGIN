//! Adapters: reading externally supplied visual knowledge without becoming it.
//!
//! ORIGIN's native engine is not a neural network, so a LoRA or a diffusion
//! checkpoint cannot be *executed* here. That does not make the file useless: it
//! can be parsed, identified, described and filed with provenance, and the parts
//! that cannot be recovered can be stated precisely.
//!
//! ```text
//!   safetensors   typed tensors, validated byte ranges          (the container)
//!   lora          down/up pairs, rank, alpha, target modules    (the decomposition)
//!   fingerprint   architecture family from tensor-name evidence (the source)
//!   descriptor    measurements ORIGIN can use, plus what it cannot
//!   report        one JSON body with provenance and limitations
//! ```
//!
//! The boundary is the point. No part of this module writes into the renderer, and
//! nothing here claims that an imported adapter's *look* has been reproduced.

pub mod descriptor;
pub mod fingerprint;
pub mod lora;
pub mod report;
pub mod safetensors;

pub use descriptor::{Descriptor, Unrecoverable};
pub use fingerprint::Architecture;
pub use lora::{LoraInfo, LoraPair};
pub use report::AdapterReport;
pub use safetensors::{Dtype, Safetensors, TensorInfo};

/// Inspect any safetensors file. The bytes are parsed, never executed.
///
/// The error is specific about what is wrong with the container: this is the
/// function the HTTP layer calls, so its messages are what a person sees after
/// dropping a malformed file.
pub fn inspect(bytes: &[u8]) -> Result<AdapterReport, String> {
    let st = Safetensors::parse(bytes)?;
    let architecture = fingerprint::identify(&st);
    let lora = lora::inspect(&st, bytes);
    let (descriptors, unrecoverable) =
        descriptor::derive(&st, &lora, architecture.as_ref());
    Ok(AdapterReport::from_parts(
        bytes.len(),
        crate::util::sha256::digest_hex(bytes),
        &st,
        architecture,
        lora,
        descriptors,
        unrecoverable,
    ))
}

/// The common case for the HTTP layer: inspect or explain why not.
pub fn inspect_json(bytes: &[u8]) -> Result<serde_json::Value, String> {
    inspect(bytes).map(|r| r.to_json())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_malformed_file_is_rejected_with_a_reason() {
        let err = inspect(&[0u8; 4]).unwrap_err();
        assert!(err.contains("at least 8"), "{err}");
    }

    #[test]
    fn a_header_length_of_zero_is_rejected() {
        let mut file = 0u64.to_le_bytes().to_vec();
        file.extend_from_slice(b"{}");
        let err = inspect(&file).unwrap_err();
        assert!(err.contains("zero"), "{err}");
    }

    #[test]
    fn a_valid_empty_tensor_map_reports_no_lora() {
        let text = b"{}";
        let mut file = (text.len() as u64).to_le_bytes().to_vec();
        file.extend_from_slice(text);
        let r = inspect(&file).unwrap();
        assert_eq!(r.format, "safetensors");
        assert_eq!(r.tensors, 0);
        assert!(!r.lora.is_lora());
        assert!(r.architecture.is_none());
        assert!(!r.compatible_with_origin);
    }
}
