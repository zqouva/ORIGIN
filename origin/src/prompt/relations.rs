//! Relations between nouns: what is attached to what, held by whom, inside what.
//!
//! The rules are keyed on prepositions and verbs, and on the *category* of the
//! noun the phrase points at. `in a high ponytail` is an attachment because a
//! ponytail is hair; `in a city street` is containment because a street is an
//! environment. One rule, two meanings, decided by the lexicon.
//!
//! Two details that make the rules work on real prompts:
//!
//! * A preposition points at the **head** of its noun phrase, not at the first
//!   noun it meets. `in a city street` names the street, not the city, so the
//!   span after the preposition is read up to the next preposition or
//!   conjunction and its last noun is the head.
//! * A clause with no relation word and no figure — `large red bow` — rides on
//!   the last thing mentioned. Prompts are written with commas between an object
//!   and its accessory, and requiring a preposition would lose every such case.

use serde::{Deserialize, Serialize};

use super::parse::Clause;
use super::tags::{self, Bound, Category};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelKind {
    /// `from` rides on `to` (a bow on a ponytail).
    AttachedTo,
    /// `from` is worn by `to`.
    Worn,
    /// `from` is held by `to`.
    Held,
    /// `from` is part of `to`'s body.
    PartOf,
    InFront,
    Behind,
    /// `from` is inside the environment `to`.
    Inside,
    /// `from` rests on `to`.
    SupportedBy,
    /// `from` faces `to`.
    Facing,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposition {
    pub kind: RelKind,
    pub from: String,
    pub to: String,
    pub weight: f32,
    pub evidence: String,
}

/// Words that end a noun phrase. A preposition's object stops here.
const DELIMITERS: &[&str] = &[
    "with", "in", "on", "at", "and", "or", "wearing", "holding", "behind", "under", "over",
    "near", "of", "to", "from", "facing", "towards", "toward",
];

pub fn extract(clauses: &[Clause]) -> Vec<Proposition> {
    let mut out: Vec<Proposition> = Vec::new();
    let mut figure = String::from("character");
    let mut last_noun: Option<String> = None;

    for clause in clauses {
        let facts = tags::read(&clause.words);
        if let Some(f) = facts.nouns.iter().find(|b| b.category.is_figure()) {
            figure = f.noun.to_string();
        }
        let mut fired = false;

        for (i, word) in clause.words.iter().enumerate() {
            let before = facts
                .nouns
                .iter()
                .filter(|b| b.at < i)
                .last()
                .map(|b| (b.noun.to_string(), b.category));
            let after = head_after(&clause.words, &facts.nouns, i);
            let host = before
                .clone()
                .map(|(n, _)| n)
                .or_else(|| last_noun.clone())
                .unwrap_or_else(|| figure.clone());

            match word.as_str() {
                "with" => {
                    if let Some((dep, _)) = after {
                        out.push(prop(
                            RelKind::AttachedTo,
                            &dep,
                            &host,
                            clause.weight,
                            format!("'with' at {i}: {dep} rides on {host}"),
                        ));
                        fired = true;
                    }
                }
                "wearing" | "wear" => {
                    if let Some((dep, cat)) = after {
                        let kind = if cat == Category::Garment || cat == Category::Accessory {
                            RelKind::Worn
                        } else {
                            RelKind::AttachedTo
                        };
                        out.push(prop(
                            kind,
                            &dep,
                            &figure,
                            clause.weight,
                            format!("'{word}' at {i}: {dep} on {figure}"),
                        ));
                        fired = true;
                    }
                }
                "holding" | "holds" => {
                    if let Some((dep, _)) = after {
                        out.push(prop(
                            RelKind::Held,
                            &dep,
                            &figure,
                            clause.weight,
                            format!("'holding' at {i}: {figure} holds {dep}"),
                        ));
                        fired = true;
                    }
                }
                "in" | "inside" | "within" => {
                    if let Some((dep, cat)) = after {
                        match cat {
                            // `in a coat` is wearing, not attachment: a garment is
                            // on the body. `in a ponytail` is a hairstyle, so the
                            // hair rides on the head. The category decides.
                            Category::Garment => {
                                out.push(prop(
                                    RelKind::Worn,
                                    &dep,
                                    &figure,
                                    clause.weight,
                                    format!("'in' at {i}: {figure} wears {dep}"),
                                ));
                                fired = true;
                            }
                            Category::Hair | Category::Accessory => {
                                out.push(prop(
                                    RelKind::AttachedTo,
                                    &dep,
                                    &host,
                                    clause.weight,
                                    format!("'in' at {i}: {dep} rides on {host}"),
                                ));
                                fired = true;
                            }
                            Category::Environment => {
                                out.push(prop(
                                    RelKind::Inside,
                                    &figure,
                                    &dep,
                                    clause.weight,
                                    format!("'in' at {i}: {figure} is inside {dep}"),
                                ));
                                fired = true;
                            }
                            _ => {}
                        }
                    }
                }
                "on" => {
                    if let Some((dep, _)) = after {
                        let from = before
                            .clone()
                            .map(|(n, _)| n)
                            .unwrap_or_else(|| figure.clone());
                        out.push(prop(
                            RelKind::SupportedBy,
                            &from,
                            &dep,
                            clause.weight,
                            format!("'on' at {i}: {from} rests on {dep}"),
                        ));
                        fired = true;
                    }
                }
                "behind" => {
                    if let Some((dep, _)) = after {
                        out.push(prop(
                            RelKind::Behind,
                            &host,
                            &dep,
                            clause.weight,
                            format!("'behind' at {i}: {host} behind {dep}"),
                        ));
                        fired = true;
                    }
                }
                "front" => {
                    if let Some((dep, _)) = after {
                        out.push(prop(
                            RelKind::InFront,
                            &host,
                            &dep,
                            clause.weight,
                            format!("'in front of' at {i}"),
                        ));
                        fired = true;
                    }
                }
                "facing" | "towards" | "toward" => {
                    if let Some((dep, _)) = after {
                        out.push(prop(
                            RelKind::Facing,
                            &figure,
                            &dep,
                            clause.weight,
                            format!("'{word}' at {i}"),
                        ));
                        fired = true;
                    }
                }
                _ => {}
            }
        }

        // A clause that names only attachments rides on the last thing said.
        if !fired {
            for b in &facts.nouns {
                if !b.category.is_attachment() {
                    continue;
                }
                let parent = last_noun.clone().unwrap_or_else(|| figure.clone());
                if parent != b.noun {
                    out.push(prop(
                        RelKind::AttachedTo,
                        b.noun,
                        &parent,
                        clause.weight,
                        format!("bare clause: {} rides on {parent}", b.noun),
                    ));
                }
                last_noun = Some(b.noun.to_string());
            }
        }

        if let Some(b) = facts.nouns.last() {
            last_noun = Some(b.noun.to_string());
        }
    }

    let mut seen: Vec<(RelKind, String, String)> = Vec::new();
    out.retain(|p| {
        let key = (p.kind, p.from.clone(), p.to.clone());
        if seen.contains(&key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
    out
}

/// The head noun of the phrase that follows position `at`: the last noun before
/// the next delimiter. `None` when the phrase contains no noun.
fn head_after(words: &[String], nouns: &[Bound], at: usize) -> Option<(String, Category)> {
    let mut end = words.len();
    for (j, w) in words.iter().enumerate().skip(at + 1) {
        if DELIMITERS.contains(&w.as_str()) {
            end = j;
            break;
        }
    }
    nouns
        .iter()
        .filter(|b| b.at > at && b.at < end)
        .last()
        .map(|b| (b.noun.to_string(), b.category))
}

fn prop(kind: RelKind, from: &str, to: &str, weight: f32, evidence: String) -> Proposition {
    Proposition {
        kind,
        from: from.to_string(),
        to: to.to_string(),
        weight,
        evidence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::parse;

    #[test]
    fn hair_hierarchy_comes_from_prepositions() {
        let src = parse::read("brown-skinned girl, long hair in a high ponytail, large red bow");
        let props = extract(&src.positive);
        let attach: Vec<(String, String)> = props
            .iter()
            .filter(|p| p.kind == RelKind::AttachedTo)
            .map(|p| (p.from.clone(), p.to.clone()))
            .collect();
        assert!(attach.contains(&("ponytail".to_string(), "hair".to_string())));
    }

    #[test]
    fn a_bare_accessory_clause_rides_on_the_last_thing_mentioned() {
        let src = parse::read("a girl, long hair in a high ponytail, large red bow");
        let props = extract(&src.positive);
        let bow = props
            .iter()
            .find(|p| p.from == "bow" && p.kind == RelKind::AttachedTo)
            .expect("the bow clause has no preposition, so it rides on the ponytail");
        assert_eq!(bow.to, "ponytail");
    }

    #[test]
    fn a_preposition_points_at_the_head_of_its_phrase() {
        let src = parse::read("a girl in a city street");
        let props = extract(&src.positive);
        let inside = props.iter().find(|p| p.kind == RelKind::Inside).unwrap();
        assert_eq!((inside.from.as_str(), inside.to.as_str()), ("character", "street"));
    }

    #[test]
    fn a_garment_named_with_in_is_worn_not_attached() {
        let src = parse::read("a girl in a red coat");
        let props = extract(&src.positive);
        let worn = props.iter().find(|p| p.from == "coat").unwrap();
        assert_eq!(worn.kind, RelKind::Worn);
        assert_eq!(worn.to, "character");
    }

    #[test]
    fn holding_and_wearing_are_distinct() {
        let src = parse::read("a knight wearing armor, holding a sword");
        let props = extract(&src.positive);
        assert!(props.iter().any(|p| p.kind == RelKind::Worn && p.from == "armor"));
        assert!(props.iter().any(|p| p.kind == RelKind::Held && p.from == "sword"));
    }
}
