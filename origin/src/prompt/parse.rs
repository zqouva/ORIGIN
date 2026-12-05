//! Splitting prose into clauses.
//!
//! A clause is the unit the binder works in: `long hair in a high ponytail` is
//! one clause, and the fact that `long` and `high` are in the same clause as two
//! different nouns is what lets `tags::read` attach them separately.
//!
//! Clauses are split on `,` `;` `.` and newlines only. Prepositions are *not*
//! split points: `in`, `with` and `on` carry the relations that the graph is
//! built from, so throwing them away here would lose the hierarchy.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clause {
    pub text: String,
    pub words: Vec<String>,
    pub weight: f32,
    pub index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub positive: Vec<Clause>,
    pub negative: Vec<Clause>,
}

pub fn read(source: &str) -> Source {
    let (positive, negative) = match source.split_once("--no") {
        Some((a, b)) => (a, Some(b)),
        None => (source, None),
    };
    let mut out = Source::default();
    for (i, piece) in split_pieces(positive).into_iter().enumerate() {
        let (text, weight) = split_weight(&piece);
        let words = tokens(&text);
        if words.is_empty() {
            continue;
        }
        out.positive.push(Clause {
            text: words.join(" "),
            words,
            weight,
            index: i,
        });
    }
    if let Some(neg) = negative {
        for (i, piece) in split_pieces(neg).into_iter().enumerate() {
            let words = tokens(&piece);
            if words.is_empty() {
                continue;
            }
            out.negative.push(Clause {
                text: words.join(" "),
                words,
                weight: 1.0,
                index: i,
            });
        }
    }
    out
}

fn split_pieces(text: &str) -> Vec<String> {
    text.split([',', ';', '.', '\n'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// `(mug:1.4)` → ("mug", 1.4); `mug:1.4` → ("mug", 1.4); anything else keeps
/// weight 1. Weights are clamped to `[0.1, 3.0]` so no clause can outvote every
/// other clause in the prompt.
pub fn split_weight(piece: &str) -> (String, f32) {
    let p = piece.trim();
    if let Some(inner) = p.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        if let Some((text, w)) = inner.rsplit_once(':') {
            if let Ok(v) = w.trim().parse::<f32>() {
                return (text.trim().to_string(), v.clamp(0.1, 3.0));
            }
        }
        return (inner.trim().to_string(), 1.0);
    }
    if let Some((text, w)) = p.rsplit_once(':') {
        if let Ok(v) = w.trim().parse::<f32>() {
            return (text.trim().to_string(), v.clamp(0.1, 3.0));
        }
    }
    (p.to_string(), 1.0)
}

/// Lowercase, split on whitespace, trim punctuation but keep `-` so
/// `brown-skinned` and `close-up` stay one word.
pub fn tokens(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|t| {
            t.trim_matches(|c: char| !(c.is_alphanumeric() || c == '-'))
                .to_ascii_lowercase()
        })
        .filter(|t| !t.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clauses_keep_prepositions_inside_them() {
        let s = read("a girl in a red coat, dusk street");
        assert_eq!(s.positive.len(), 2);
        assert!(s.positive[0].words.contains(&"in".to_string()));
        assert!(s.positive[1].words.contains(&"dusk".to_string()));
    }

    #[test]
    fn negatives_are_separated_and_weighted_independently() {
        let s = read("a girl, long hair --no text, watermark");
        assert_eq!(s.positive.len(), 2);
        assert_eq!(s.negative.len(), 2);
        assert_eq!(s.negative[1].words, vec!["watermark"]);
    }

    #[test]
    fn weights_are_read_and_clamped() {
        assert_eq!(split_weight("(mug:1.4)"), ("mug".into(), 1.4));
        assert_eq!(split_weight("mug:9").1, 3.0);
        assert_eq!(split_weight("close-up"), ("close-up".into(), 1.0));
    }

    #[test]
    fn hyphenated_words_stay_whole() {
        assert_eq!(tokens("brown-skinned, close-up."), vec!["brown-skinned", "close-up"]);
    }
}
