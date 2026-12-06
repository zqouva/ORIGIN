//! Normalisation: aliases, counts, and contradictions.
//!
//! Two rules, both of which the rest of the pipeline relies on:
//!
//! 1. One value per attribute key. When a prompt says `long hair` and `short
//!    hair`, the higher-weighted clause wins and the contradiction is *recorded*
//!    rather than silently resolved.
//! 2. A count is a property of the subject, not another subject: `two
//!    characters` is one entity with `count: 2` until the composition planner
//!    splits it, so the graph never contains a half-described duplicate.

use std::collections::BTreeMap;

use super::semantic::Attribute;
use super::tags::AttrKey;

/// Collapse bindings to one value per key, reporting every contradiction.
pub fn merge(bindings: &[(AttrKey, String, f32)]) -> (BTreeMap<AttrKey, Attribute>, Vec<String>) {
    let mut best: BTreeMap<AttrKey, Attribute> = BTreeMap::new();
    let mut conflicts: Vec<String> = Vec::new();
    for (key, value, weight) in bindings {
        match best.get(key) {
            Some(existing) if existing.value != *value => {
                if *weight > existing.weight {
                    conflicts.push(format!(
                        "{}: kept '{}' over '{}' (weight {:.2} > {:.2})",
                        key.as_str(),
                        value,
                        existing.value,
                        weight,
                        existing.weight
                    ));
                    best.insert(
                        *key,
                        Attribute {
                            value: value.clone(),
                            weight: *weight,
                            evidence: format!("clause weight {weight:.2}"),
                        },
                    );
                } else {
                    conflicts.push(format!(
                        "{}: kept '{}' over '{}' (weight {:.2} >= {:.2})",
                        key.as_str(),
                        existing.value,
                        value,
                        existing.weight,
                        weight
                    ));
                }
            }
            Some(_) => {}
            None => {
                best.insert(
                    *key,
                    Attribute {
                        value: value.clone(),
                        weight: *weight,
                        evidence: format!("clause weight {weight:.2}"),
                    },
                );
            }
        }
    }
    (best, conflicts)
}

/// A count word in the clause, if any. Only figures are counted.
pub fn count_in(words: &[String]) -> Option<u8> {
    for w in words {
        let n = match w.as_str() {
            "one" | "single" | "a" | "an" => 1,
            "two" | "both" | "pair" => 2,
            "three" => 3,
            "four" => 4,
            "five" => 5,
            "six" => 6,
            other => match other.parse::<u8>() {
                Ok(v) if (1..=6).contains(&v) => v,
                _ => continue,
            },
        };
        return Some(n);
    }
    None
}

/// Does the prompt describe more than one figure? Used by the graph builder to
/// decide whether a count means "two bodies in frame" or "one body, described
/// twice".
pub fn is_multiple(count: u8) -> bool {
    count > 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contradictions_keep_the_heavier_clause_and_are_reported() {
        let (m, c) = merge(&[
            (AttrKey::HairLength, "long".into(), 0.8),
            (AttrKey::HairLength, "short".into(), 1.4),
        ]);
        assert_eq!(m[&AttrKey::HairLength].value, "short");
        assert_eq!(c.len(), 1);
        assert!(c[0].contains("kept 'short'"));
    }

    #[test]
    fn agreement_is_not_a_conflict() {
        let (m, c) = merge(&[
            (AttrKey::Color, "red".into(), 1.0),
            (AttrKey::Color, "red".into(), 0.6),
        ]);
        assert_eq!(m[&AttrKey::Color].value, "red");
        assert!(c.is_empty());
    }

    #[test]
    fn counts_are_read_from_words_and_digits() {
        assert_eq!(count_in(&["two".into(), "characters".into()]), Some(2));
        assert_eq!(count_in(&["a".into(), "girl".into()]), Some(1));
        assert_eq!(count_in(&["a".into(), "girl".into(), "3".into()]), Some(1));
    }
}
