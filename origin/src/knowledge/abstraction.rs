//! Reusable abstractions: a feature key plus the structural parameters that
//! produced a good frame for it.
//!
//! An abstraction is not a picture and not a model weight. It is the knob vector
//! that a construction was solved to, indexed by *what the prompt asked for*.
//! Retrieval can only seed a later construction; the solver and the evaluators
//! still decide whether the result is good, so a stale abstraction cannot make a
//! frame succeed by being remembered.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::prompt::SemanticIntent;
use crate::util::sha256::digest_hex;

use super::provenance::Provenance;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Abstraction {
    pub key: String,
    pub version: u32,
    pub knobs: BTreeMap<String, f32>,
    /// The evaluator scores this version was measured at. Kept per version so a
    /// rollback restores the evidence as well as the parameters.
    pub scores: BTreeMap<String, f32>,
    pub total: f32,
    /// How many independent attempts have supported this version.
    pub support: u32,
    pub provenance: Provenance,
    /// True only for the version the store currently resolves for `key`.
    pub active: bool,
}

impl Abstraction {
    pub fn new(
        key: impl Into<String>,
        knobs: BTreeMap<String, f32>,
        scores: BTreeMap<String, f32>,
        total: f32,
        provenance: Provenance,
    ) -> Abstraction {
        Abstraction {
            key: key.into(),
            version: 0,
            knobs,
            scores,
            total,
            support: 1,
            provenance,
            active: true,
        }
    }

    /// Whether this version beats `other` by at least `min_delta`.
    pub fn improves_on(&self, other: &Abstraction, min_delta: f32) -> bool {
        self.total > other.total + min_delta
    }
}

/// A stable key for "the same kind of request".
///
/// The key is a digest of the semantic features that change *structure*: subject
/// nouns and categories, their bound attributes, how many there are, the framing,
/// the environment and the style words. Two prompts that produce the same
/// structure therefore share experience; two that differ in a way the structure
/// cares about do not.
pub fn feature_key(intent: &SemanticIntent) -> String {
    let mut features: Vec<String> = Vec::new();
    for subject in &intent.subjects {
        features.push(format!(
            "subject\t{}\t{}\t{}\tcount={}",
            subject.noun.to_ascii_lowercase(),
            subject.category.as_str(),
            subject.id,
            subject.count
        ));
        for (k, v) in &subject.attributes {
            features.push(format!("attr\t{}\t{}\t{}", subject.id, k.as_str(), v.value));
        }
        for c in &subject.components {
            features.push(format!(
                "part\t{}\t{}\t{}",
                subject.id,
                c.noun.to_ascii_lowercase(),
                c.category.as_str()
            ));
            for (k, v) in &c.attributes {
                features.push(format!("part-attr\t{}\t{}\t{}", c.id, k.as_str(), v.value));
            }
        }
        features.push(format!("pose\t{}\t{:.3}", subject.id, subject.pose.dynamic));
        for limb in &subject.pose.limbs {
            features.push(format!("limb\t{}\t{:?}\t{:?}", subject.id, limb.limb, limb.action));
        }
    }
    if let Some(env) = &intent.scene.environment {
        features.push(format!("scene\t{}\t{}", env.noun.to_ascii_lowercase(), env.category.as_str()));
    }
    for l in &intent.scene.lighting {
        features.push(format!("lighting\t{}", l.to_ascii_lowercase()));
    }
    let mut styles: Vec<String> = intent
        .style
        .names
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    styles.sort();
    for s in styles {
        features.push(format!("style\t{s}"));
    }
    features.push(format!(
        "framing\t{}",
        serde_json::to_string(&intent.composition.framing).unwrap_or_default()
    ));

    // Sorted so prompt word order cannot split one feature class into two.
    features.sort();
    features.dedup();
    let body = features.join("\n");
    format!("k1-{}", &digest_hex(body.as_bytes())[..20])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt;

    #[test]
    fn the_same_request_has_the_same_key() {
        let a = feature_key(&prompt::interpret(
            "brown-skinned anime girl, long hair in a high ponytail, large red bow",
        ));
        let b = feature_key(&prompt::interpret(
            "brown-skinned anime girl, long hair in a high ponytail, large red bow",
        ));
        assert_eq!(a, b);
        assert!(a.starts_with("k1-"));
    }

    #[test]
    fn a_different_noun_is_a_different_key() {
        let girl = feature_key(&prompt::interpret("a girl with long hair"));
        let tree = feature_key(&prompt::interpret("a tree with long branches"));
        assert_ne!(girl, tree);
    }

    #[test]
    fn an_attribute_that_changes_structure_changes_the_key() {
        let long = feature_key(&prompt::interpret("a girl with long hair"));
        let short = feature_key(&prompt::interpret("a girl with short hair"));
        assert_ne!(long, short);
    }

    #[test]
    fn style_words_are_part_of_the_key_but_word_order_is_not() {
        let a = feature_key(&prompt::interpret("a girl, watercolor, soft light"));
        let b = feature_key(&prompt::interpret("a girl, soft light, watercolor"));
        assert_eq!(a, b);
        let c = feature_key(&prompt::interpret("a girl, manga"));
        assert_ne!(a, c);
    }
}
