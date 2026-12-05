//! L4 — language.
//!
//! Natural language enters here and leaves as terms. The parser is a small,
//! inspectable grammar of weighted tags; it does not rewrite, expand, or guess.
//! What it could not place is reported as `unplaced` rather than silently
//! dropped, because a tag the system ignored is a fact about the system.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tag {
    pub text: String,
    pub role: String,
    pub weight: f32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Params {
    pub shot: f32,
    pub temp: f32,
    pub contrast: f32,
    pub detail: f32,
    pub grain: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Parsed {
    pub terms: Vec<Tag>,
    pub negative: Vec<Tag>,
    pub params: Params,
    pub prose: String,
    pub note: String,
    pub unplaced: Vec<String>,
}

const SUBJECTS: &[&str] = &[
    "mug", "cup", "bottle", "vase", "desk", "table", "street", "city", "room", "window",
    "portrait", "face", "person", "figure", "cat", "dog", "flower", "tree", "mountain", "sea",
    "boat", "car", "train", "lantern", "lamp", "book", "chair", "house", "tower", "bridge",
    "sky", "cloud", "moon", "sun", "rain", "snow", "smoke", "glass", "fruit", "bowl",
];

const LIGHT: &[&str] = &[
    "warm", "cool", "cold", "night", "dusk", "dawn", "sunset", "sunrise", "neon", "moonlight",
    "candle", "backlit", "rim", "soft", "hard", "overcast", "golden", "blue hour", "fluorescent",
];

const SHOT: &[&str] = &[
    "close up", "closeup", "macro", "wide", "wide shot", "medium", "portrait shot", "profile",
    "top down", "low angle", "high angle", "three quarter", "full body", "head and shoulders",
    "establishing", "detail",
];

const STYLE: &[&str] = &[
    "photoreal", "painterly", "flat", "cel", "manga", "watercolor", "lineart", "ink", "pixel",
    "anime", "sketch", "grain", "film", "matte", "glossy", "minimal", "brutalist", "soft focus",
];

const PALETTE: &[&str] = &[
    "violet", "ember", "teal", "noir", "sakura", "pastel", "monochrome", "sepia", "neon pink",
    "cold blue", "forest", "sand",
];

const MOOD: &[&str] = &[
    "calm", "quiet", "lonely", "tense", "dreamy", "melancholy", "hopeful", "uneasy", "warmth",
    "still", "busy", "empty",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Subject,
    Light,
    Shot,
    Style,
    Palette,
    Mood,
    Negated,
    Unknown,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Subject => "subject",
            Role::Light => "light",
            Role::Shot => "shot",
            Role::Style => "style",
            Role::Palette => "palette",
            Role::Mood => "mood",
            Role::Negated => "negated",
            Role::Unknown => "unknown",
        }
    }
}

pub fn classify(text: &str) -> Role {
    let t = text.trim().to_ascii_lowercase();
    if SUBJECTS.iter().any(|s| t == *s || t.starts_with(&format!("{s} "))) {
        return Role::Subject;
    }
    if SHOT.iter().any(|s| t.contains(s)) {
        return Role::Shot;
    }
    if LIGHT.iter().any(|s| t.contains(s)) {
        return Role::Light;
    }
    if STYLE.iter().any(|s| t.contains(s)) {
        return Role::Style;
    }
    if PALETTE.iter().any(|s| t.contains(s)) {
        return Role::Palette;
    }
    if MOOD.iter().any(|s| t.contains(s)) {
        return Role::Mood;
    }
    Role::Unknown
}

/// First subject word mentioned anywhere in the prose, in reading order.
///
/// `classify` only sees whole comma-separated terms, so a prompt written as a
/// sentence ("a ceramic mug on a wooden table") carries no subject tag at all.
/// This finds the subject the sentence actually names.
pub fn subject_in(text: &str) -> Option<String> {
    let t = text.to_ascii_lowercase();
    let bytes = t.as_bytes();
    let mut best: Option<(usize, &'static str)> = None;
    for s in SUBJECTS {
        let mut from = 0usize;
        while let Some(i) = t[from..].find(s) {
            let at = from + i;
            let end = at + s.len();
            let before_ok = at == 0 || !bytes[at - 1].is_ascii_alphanumeric();
            let after_ok = end >= bytes.len() || !bytes[end].is_ascii_alphanumeric();
            if before_ok && after_ok {
                if best.map(|(bi, _)| at < bi).unwrap_or(true) {
                    best = Some((at, s));
                }
                break;
            }
            from = at + 1;
        }
    }
    best.map(|(_, s)| s.to_string())
}

/// Parse `"(mug:1.4), desk, warm light, close up"` plus `--negative` clauses.
pub fn parse(input: &str) -> Parsed {
    let mut terms: Vec<Tag> = Vec::new();
    let mut negative: Vec<Tag> = Vec::new();
    let mut unplaced: Vec<String> = Vec::new();
    let mut params = Params {
        contrast: 1.0,
        detail: 1.0,
        ..Default::default()
    };
    let mut prose_parts: Vec<String> = Vec::new();

    let (positive, neg) = match input.split_once("--no ") {
        Some((a, b)) => (a, Some(b)),
        None => (input, None),
    };

    for raw in positive.split([',', ';', '\n']) {
        let piece = raw.trim();
        if piece.is_empty() {
            continue;
        }
        let (text, weight) = split_weight(piece);
        if text.is_empty() {
            continue;
        }
        let role = classify(&text);
        if role == Role::Unknown {
            unplaced.push(text.clone());
        }
        if role == Role::Shot {
            params.shot = (params.shot + (weight - 1.0)).clamp(-1.0, 1.0);
        }
        if role == Role::Light {
            let w = light_polarity(&text);
            params.temp = (params.temp + (w + (weight - 1.0))).clamp(-1.0, 1.0);
        }
        if role == Role::Style {
            match text.to_ascii_lowercase().as_str() {
                "soft focus" | "dreamy" => params.detail -= 0.25,
                "grain" | "film" => params.grain += 0.4,
                "glossy" => params.contrast += 0.15,
                "matte" => params.contrast -= 0.1,
                _ => {}
            }
        }
        prose_parts.push(text.clone());
        terms.push(Tag {
            text,
            role: role.as_str().to_string(),
            weight,
        });
    }

    if let Some(neg) = neg {
        for raw in neg.split([',', '.', ';']) {
            let piece = raw.trim();
            if piece.is_empty() {
                continue;
            }
            let (text, weight) = split_weight(piece);
            negative.push(Tag {
                text: text.clone(),
                role: Role::Negated.as_str().to_string(),
                weight,
            });
            params.grain -= 0.1 * weight;
        }
    }

    if terms.iter().any(|t| t.text.contains("night")) {
        params.temp -= 0.35;
        params.contrast += 0.12;
    }
    params.contrast = params.contrast.clamp(0.6, 1.6);
    params.detail = params.detail.clamp(0.4, 1.6);
    params.grain = params.grain.clamp(0.0, 1.0);

    let placed = terms.len();
    Parsed {
        terms,
        negative,
        params,
        prose: prose_parts.join(", "),
        note: format!(
            "{placed} tag{} read; {} unplaced",
            if placed == 1 { "" } else { "s" },
            unplaced.len()
        ),
        unplaced,
    }
}

/// `(mug:1.4)` → ("mug", 1.4); `(warm light)` → ("warm light", 1.0);
/// `mug:1.4` → ("mug", 1.4). Anything else keeps its text and weight 1.
fn split_weight(piece: &str) -> (String, f32) {
    let p = piece.trim();
    if let Some(inner) = p.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        if let Some((text, w)) = inner.rsplit_once(':') {
            if let Ok(weight) = w.trim().parse::<f32>() {
                return (text.trim().to_string(), weight.clamp(0.1, 3.0));
            }
        }
        return (inner.trim().to_string(), 1.0);
    }
    if let Some((text, w)) = p.rsplit_once(':') {
        if let Ok(weight) = w.trim().parse::<f32>() {
            return (text.trim().to_string(), weight.clamp(0.1, 3.0));
        }
    }
    (p.to_string(), 1.0)
}

fn light_polarity(text: &str) -> f32 {
    let t = text.to_ascii_lowercase();
    if ["warm", "golden", "sunset", "sunrise", "candle", "ember"].iter().any(|w| t.contains(w)) {
        -0.4
    } else if ["cool", "cold", "blue hour", "moonlight", "neon", "overcast", "fluorescent"]
        .iter()
        .any(|w| t.contains(w))
    {
        0.4
    } else {
        0.0
    }
}

/// The composer behind `/api/prompt/compose`: structured fields to prose, tags
/// and a negative list. Pure substitution — no model, no rewriter.
pub fn compose(subject: &str, shot: &str, light: &str, palette: &str, extra: &str) -> serde_json::Value {
    let mut tags: Vec<String> = Vec::new();
    let mut push = |s: &str| {
        let s = s.trim();
        if !s.is_empty() {
            tags.push(s.to_string());
        }
    };
    push(subject);
    if !shot.is_empty() {
        push(shot);
    }
    if !light.is_empty() {
        push(light);
    }
    if !palette.is_empty() && palette != "none" {
        push(palette);
    }
    for part in extra.split(',') {
        push(part);
    }
    let prose = if tags.is_empty() {
        "an empty frame".to_string()
    } else if tags.len() == 1 {
        tags[0].clone()
    } else {
        format!("{}, {}", tags[..tags.len() - 1].join(", "), tags[tags.len() - 1])
    };
    let negative = "blurry, text, watermark, extra limbs, duplicated subject";
    serde_json::json!({
        "ok": true,
        "prose": prose,
        "tags": tags.join(", "),
        "negative": negative,
        "note": format!("{} tags composed from fields; nothing rewritten", tags.len()),
    })
}
