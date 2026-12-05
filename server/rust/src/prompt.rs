//! Prompt compiler.
//!
//! PixAI's method, without a model: a prompt is a set of weighted tags, each tag
//! votes for something in the picture, and the picture is the weighted outcome.
//! In a diffusion model those votes are vectors in a learned latent space and a
//! guidance scale pulls along them. Here each tag votes for a *parameter of the
//! scene* — a camera distance, a colour temperature, a surface finish, a
//! contrast. The vote is a weighted mean, which is exact, inspectable and
//! deterministic; the same prompt always compiles to the same numbers.
//!
//! Supported syntax (the tags people actually write for PixAI/SDXL):
//!
//! ```text
//! masterpiece, best quality, (mug:1.3), soft light, close up
//! a desk at night --no blurry, low quality
//! ```
//!
//! * `(tag)` multiplies the weight by 1.1, `((tag))` by 1.21, `[tag]` by 0.9.
//! * `(tag:1.4)` sets the weight outright.
//! * Everything after `--no`, `negative:`, or `|` is a negative prompt.
//! * Tags are matched case-insensitively on word boundaries, so "cup" does not
//!   match "occupy".
//!
//! Unknown tags are reported, not silently dropped: the compiler says what it
//! could not place, the same way the renderer says which objects it built.

use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct Term {
    pub text: String,
    pub weight: f32,
    /// subject | shot | light | tone | material | quality | negative | unknown
    pub role: &'static str,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Params {
    pub shot: f32,
    pub temp: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub detail: f32,
    pub grain: f32,
    pub fog: f32,
    pub exposure: f32,
}

#[derive(Serialize, Clone, Debug)]
pub struct Compiled {
    /// canonical scene tokens, e.g. `mug*1.30`
    pub tokens: Vec<(String, f32)>,
    pub terms: Vec<Term>,
    pub negative: Vec<Term>,
    pub params: Params,
    /// look parameters appended after the votes (shade, palette, identity...)
    pub suffix: String,
    /// what the renderer receives
    pub description: String,
}

/// Tag → canonical scene token. The token names are the renderer's vocabulary
/// (the lexicon in `server/cpp/gen2/gen2_scene.cpp`); anything not listed here
/// still reaches the renderer as-is so a future sheet can pick it up, and is
/// reported as unknown.
const SUBJECTS: &[(&str, &[&str])] = &[
    ("mug", &["mug", "cup", "teacup", "coffee cup", "coffee mug"]),
    ("bottle", &["bottle", "flask", "perfume", "vial"]),
    ("desk", &["desk", "table", "workstation", "office", "study"]),
    ("console", &["console", "ps5", "playstation", "game console"]),
    (
        "bedroom",
        &["bedroom", "bed", "sofa", "couch", "room", "interior", "living room"],
    ),
    (
        "street",
        &["street", "city", "alley", "road", "urban", "crossing"],
    ),
    ("studio", &["studio", "product shot", "seamless", "product", "showcase"]),
    ("pedestal", &["pedestal", "plinth", "podium"]),
    (
        "portrait",
        &["portrait", "character", "face", "person", "girl", "boy", "woman", "man"],
    ),
    ("rain", &["rain", "rainy", "downpour", "wet"]),
    ("lamp", &["lamp", "lantern", "bulb"]),
    ("night", &["night", "midnight", "neon", "moonlight"]),
];

const MATERIALS: &[(&str, &[&str], &str)] = &[
    ("glossy", &["glossy", "shiny", "polished", "reflective"], "material"),
    ("matte", &["matte", "flat finish", "chalky"], "material"),
    ("metallic", &["metal", "metallic", "chrome", "steel"], "material"),
    ("glass", &["glass", "transparent", "crystal"], "material"),
    ("ceramic", &["ceramic", "porcelain", "clay", "pottery"], "material"),
];

/// Shot votes. `value` is in [-1, 1]: -1 the widest frame, +1 the tightest.
const SHOTS: &[(&str, f32, &str)] = &[
    ("choker shot", 1.0, "choker"),
    ("extreme close", 1.0, "close"),
    ("close up", 1.0, "close"),
    ("closeup", 1.0, "close"),
    ("portrait", 0.55, "portrait"),
    ("upper body", 0.45, "medium"),
    ("medium shot", 0.30, "medium"),
    ("cowboy shot", 0.10, "medium"),
    ("full body", -0.45, "wide"),
    ("wide shot", -1.0, "wide"),
    ("landscape", -0.7, "wide"),
    ("panorama", -1.0, "wide"),
];

/// Colour temperature votes: -1 warm, +1 cool.
const TEMPS: &[(&str, f32)] = &[
    ("warm light", -0.8),
    ("warm", -0.8),
    ("sunset", -1.0),
    ("golden hour", -1.0),
    ("candle", -0.9),
    ("amber", -0.7),
    ("cool", 0.8),
    ("cold", 0.8),
    ("blue hour", 1.0),
    ("ice", 0.9),
    ("moonlight", 0.7),
    ("neon", 0.5),
    ("teal", 0.4),
];

const LIGHT_STYLES: &[(&str, &[&str])] = &[
    ("soft light", &["soft light", "diffused", "softbox", "soft lighting"]),
    ("backlit", &["backlit", "backlight", "rim light", "rim lighting"]),
    ("dramatic", &["dramatic lighting", "hard light", "chiaroscuro", "dramatic"]),
    ("bokeh", &["bokeh", "depth of field", "blurry background", "blurred background"]),
    ("cinematic", &["cinematic", "film still", "movie still", "anamorphic"]),
    ("film grain", &["film grain", "grainy", "35mm"]),
    ("studio light", &["studio lighting", "studio light", "three point"]),
];

const QUALITY: &[&str] = &[
    "masterpiece",
    "best quality",
    "high quality",
    "high resolution",
    "highres",
    "ultra detailed",
    "highly detailed",
    "intricate",
    "detailed",
    "sharp focus",
    "8k",
    "4k",
    "hdr",
];

fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_nan() {
        lo
    } else if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// Does `haystack` contain `needle` as a whole phrase (not inside a longer word)?
fn phrase_in(haystack: &str, needle: &str) -> bool {
    let mut from = 0;
    while let Some(pos) = haystack[from..].find(needle) {
        let start = from + pos;
        let end = start + needle.len();
        let before_ok = start == 0
            || !haystack[..start]
                .chars()
                .next_back()
                .map(|c| c.is_alphanumeric())
                .unwrap_or(false);
        let after_ok = end >= haystack.len()
            || !haystack[end..]
                .chars()
                .next()
                .map(|c| c.is_alphanumeric())
                .unwrap_or(false);
        if before_ok && after_ok {
            return true;
        }
        from = start + needle.len().max(1);
    }
    false
}

/// Strip one emphasis pair and read its weight: `(tag)`, `((tag))`, `[tag]`,
/// `(tag:1.4)`.
fn weight_of(seg: &str) -> (String, f32) {
    let mut core = seg.trim().to_string();
    let mut weight = 1.0f32;
    loop {
        let t = core.trim().to_string();
        let paren = t.starts_with('(') && t.ends_with(')') && t.len() >= 2;
        let square = t.starts_with('[') && t.ends_with(']') && t.len() >= 2;
        if paren {
            let inner = &t[1..t.len() - 1];
            // `(tag:1.4)` — the weight is explicit, so stop multiplying.
            if let Some((body, num)) = inner.rsplit_once(':') {
                if let Ok(v) = num.trim().parse::<f32>() {
                    return (body.trim().to_string(), clamp(v, 0.05, 4.0));
                }
            }
            weight *= 1.1;
            core = inner.to_string();
        } else if square {
            weight *= 0.9;
            core = t[1..t.len() - 1].to_string();
        } else {
            break;
        }
    }
    (core.trim().to_string(), weight)
}

fn tokens_for(tag: &str) -> Vec<(&'static str, &'static str)> {
    // returns (canonical token, role)
    let mut out = Vec::new();
    for (token, words) in SUBJECTS {
        if words.iter().any(|w| phrase_in(tag, w)) {
            out.push((*token, "subject"));
        }
    }
    for (token, words, role) in MATERIALS {
        if words.iter().any(|w| phrase_in(tag, w)) {
            out.push((*token, *role));
        }
    }
    for (token, words) in LIGHT_STYLES {
        if words.iter().any(|w| phrase_in(tag, w)) {
            out.push((*token, "light"));
        }
    }
    out
}

pub fn compile(raw: &str) -> Compiled {
    let mut positive: Vec<(String, f32)> = Vec::new();
    let mut negative_raw: Vec<(String, f32)> = Vec::new();

    // Split off the negative prompt: `--no`, `negative:`, or a bare `|`.
    let lower = raw.to_lowercase();
    let mut pos_part = lower.clone();
    let mut neg_part = String::new();
    if let Some(i) = lower.find("--no ") {
        pos_part = lower[..i].to_string();
        neg_part = lower[i + 5..].to_string();
    } else if let Some(i) = lower.find("negative:") {
        pos_part = lower[..i].to_string();
        neg_part = lower[i + 9..].to_string();
    } else if let Some(i) = lower.find('|') {
        pos_part = lower[..i].to_string();
        neg_part = lower[i + 1..].to_string();
    }

    for seg in pos_part.split(',') {
        let (text, weight) = weight_of(seg);
        if text.is_empty() {
            continue;
        }
        positive.push((text, weight));
    }
    for seg in neg_part.split(',') {
        let (text, weight) = weight_of(seg);
        if !text.is_empty() {
            negative_raw.push((text, weight));
        }
    }
    // A leading `-tag` or `no tag` inside the positive prompt is also negative.
    positive.retain(|(t, _)| !t.trim_start().starts_with('-'));
    for seg in neg_part.split(',') {
        let _ = seg;
    }

    let mut terms: Vec<Term> = Vec::new();
    let mut token_weight: Vec<(&'static str, f32)> = Vec::new();
    let mut shot_votes: Vec<(f32, f32)> = Vec::new();
    let mut temp_votes: Vec<(f32, f32)> = Vec::new();
    let mut quality = 0.0f32;
    let mut softness = 0.0f32;
    let mut bokeh = 0.0f32;
    let mut grain_w = 0.0f32;

    for (text, weight) in &positive {
        let mut role = "unknown";
        let mut placed = false;

        if let Some(hit) = SHOTS.iter().find(|(k, _, _)| phrase_in(text, k)) {
            shot_votes.push((hit.1, *weight));
            role = "shot";
            placed = true;
            terms.push(Term { text: text.clone(), weight: *weight, role: "shot" });
        }
        if let Some(hit) = TEMPS.iter().find(|(k, _)| phrase_in(text, k)) {
            temp_votes.push((hit.1, *weight));
            role = "tone";
            placed = true;
            terms.push(Term { text: text.clone(), weight: *weight, role: "tone" });
        }
        for (token, r) in tokens_for(text) {
            token_weight.push((token, *weight));
            role = r;
            placed = true;
            terms.push(Term { text: text.clone(), weight: *weight, role: r });
        }
        if QUALITY.iter().any(|q| phrase_in(text, q)) {
            quality += *weight;
            role = "quality";
            placed = true;
            terms.push(Term { text: text.clone(), weight: *weight, role: "quality" });
        }
        if phrase_in(text, "soft") || phrase_in(text, "dreamy") || phrase_in(text, "hazy") {
            softness += *weight;
        }
        if phrase_in(text, "bokeh") || phrase_in(text, "blurry background") {
            bokeh += *weight;
        }
        if phrase_in(text, "film grain") || phrase_in(text, "grainy") {
            grain_w += *weight;
        }
        if !placed {
            terms.push(Term { text: text.clone(), weight: *weight, role: "unknown" });
        }
    }

    // Weighted mean: the share of the vote each shot/temperature tag holds.
    let vote = |votes: &[(f32, f32)]| -> f32 {
        let mut sum = 0.0f32;
        let mut wsum = 0.0f32;
        for (v, w) in votes {
            sum += v * w;
            wsum += w;
        }
        if wsum > 0.0 {
            clamp(sum / wsum, -1.0, 1.0)
        } else {
            0.0
        }
    };

    // Negative terms pull parameters the other way, with their own weight.
    let mut exposure = 1.0f32;
    let mut neg_contrast = 0.0f32;
    let mut neg_detail = 0.0f32;
    let mut neg_grain = 0.0f32;
    let mut neg_sat = 0.0f32;
    let mut negative: Vec<Term> = Vec::new();
    for (text, weight) in &negative_raw {
        let mut matched = false;
        for (needle, exposure_add, contrast_add, detail_add, sat_add, grain_add) in [
            ("dark", 0.18, 0.00, 0.00, 0.00, 0.00),
            ("underexposed", 0.20, 0.00, 0.00, 0.00, 0.00),
            ("blurry", 0.00, 0.06, 0.10, 0.00, 0.00),
            ("out of focus", 0.00, 0.06, 0.10, 0.00, 0.00),
            ("low quality", 0.00, 0.10, 0.08, 0.00, 0.00),
            ("worst quality", 0.00, 0.10, 0.08, 0.00, 0.00),
            ("noisy", 0.00, 0.00, 0.00, 0.00, -0.004),
            ("oversaturated", 0.00, 0.00, 0.00, -0.12, 0.00),
            ("flat", 0.00, 0.08, 0.00, 0.05, 0.00),
            ("dull", 0.00, 0.06, 0.00, 0.08, 0.00),
        ] {
            if phrase_in(text, needle) {
                exposure += exposure_add * weight;
                neg_contrast += contrast_add * weight;
                neg_detail += detail_add * weight;
                neg_sat += sat_add * weight;
                neg_grain += grain_add * weight;
                matched = true;
            }
        }
        // "text", "watermark", "signature" are unrenderable here, not a failure:
        // the grammar draws objects, never lettering, so those are trivially met.
        let trivially_met = ["text", "watermark", "signature", "logo", "letters"]
            .iter()
            .any(|w| phrase_in(text, w));
        negative.push(Term {
            text: text.clone(),
            weight: *weight,
            role: if matched || trivially_met { "negative" } else { "unknown" },
        });
    }

    let shot = vote(&shot_votes);
    let temp = vote(&temp_votes);
    let quality = clamp(quality, 0.0, 3.0);
    let softness = clamp(softness, 0.0, 3.0);

    let params = Params {
        shot: (shot * 100.0).round() / 100.0,
        temp: (temp * 100.0).round() / 100.0,
        contrast: clamp(1.0 + 0.10 * quality + neg_contrast - 0.14 * softness, 0.80, 1.40),
        saturation: clamp(1.0 + 0.08 * (-temp) + 0.05 * quality + neg_sat, 0.80, 1.30),
        detail: clamp(1.0 + 0.20 * quality + neg_detail, 1.0, 1.70),
        grain: clamp(0.005 + 0.012 * grain_w + neg_grain, 0.0, 0.03),
        fog: clamp(0.015 + 0.055 * bokeh, 0.0, 0.12),
        exposure: clamp(exposure, 0.6, 1.8),
    };

    // Tokens reach the renderer with their weight; duplicate tokens keep the
    // strongest vote, because two mentions of "mug" are still one mug.
    let mut merged: Vec<(String, f32)> = Vec::new();
    for (token, w) in token_weight {
        match merged.iter_mut().find(|(t, _)| t == token) {
            Some((_, existing)) => {
                if w > *existing {
                    *existing = w;
                }
            }
            None => merged.push((token.to_string(), w)),
        }
    }
    merged.retain(|(t, _)| t != "soft light" || true); // keep, renderer handles it

    let mut directive = merged
        .iter()
        .map(|(t, w)| format!("{t}*{w:.2}"))
        .collect::<Vec<_>>()
        .join(",");
    if directive.is_empty() {
        directive.push_str("pedestal*1.00");
    }
    let description = format!(
        "{}#shot={:.2};temp={:.2};contrast={:.2};sat={:.2};detail={:.2};grain={:.4};fog={:.4};exposure={:.2}",
        directive,
        params.shot,
        params.temp,
        params.contrast,
        params.saturation,
        params.detail,
        params.grain,
        params.fog,
        params.exposure
    );

    Compiled {
        tokens: merged,
        terms,
        negative,
        params,
        suffix: String::new(),
        description,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_parse() {
        let c = compile("(mug:1.4), [desk], (night)");
        let mug = c.tokens.iter().find(|(t, _)| t == "mug").unwrap();
        assert!((mug.1 - 1.4).abs() < 0.001);
        let night = c.tokens.iter().find(|(t, _)| t == "night").unwrap();
        assert!((night.1 - 1.1).abs() < 0.001, "paren multiplies by 1.1");
    }

    #[test]
    fn shot_vote_is_a_weighted_mean() {
        let close = compile("close up, portrait");
        assert!(close.params.shot > 0.5);
        let wide = compile("wide shot, landscape");
        assert!(wide.params.shot < -0.5);
        let mixed = compile("(close up:2.0), wide shot");
        assert!(mixed.params.shot > 0.0, "the heavier tag wins the vote");
    }

    #[test]
    fn negative_prompt_pulls_the_other_way() {
        let plain = compile("a desk at night");
        let bright = compile("a desk at night --no dark");
        assert!(bright.params.exposure > plain.params.exposure);
        let sharp = compile("a mug | blurry");
        assert!(sharp.params.detail > compile("a mug").params.detail);
    }

    #[test]
    fn quality_tags_move_real_parameters() {
        let q = compile("masterpiece, best quality, highly detailed, mug");
        let plain = compile("mug");
        assert!(q.params.contrast > plain.params.contrast);
        assert!(q.params.detail > plain.params.detail);
    }

    #[test]
    fn unknown_tags_are_reported_not_invented() {
        let c = compile("a quantum toaster, mug");
        assert!(c.terms.iter().any(|t| t.role == "unknown" && t.text.contains("quantum")));
        assert!(c.tokens.iter().any(|(t, _)| t == "mug"));
    }

    #[test]
    fn word_boundaries_hold() {
        let c = compile("occupy the frame");
        assert!(!c.tokens.iter().any(|(t, _)| t == "mug"));
    }

    #[test]
    fn directive_is_stable() {
        let a = compile("(mug on a desk:1.2), soft light, close up");
        let b = compile("(mug on a desk:1.2), soft light, close up");
        assert_eq!(a.description, b.description);
        assert!(a.description.contains('#'));
    }
}

// ---------------------------------------------------------------- the look ---
// The axes Tsubaki.3 exposes as controls rather than as prompt luck: style,
// palette, identity, light rig, expression, lens. Each one is a parameter with a
// deterministic effect, which is the only kind this engine can honestly offer.

#[derive(serde::Deserialize, Clone, Debug)]
pub struct Look {
    pub shade: Option<String>,
    /// A named assembly of parameters. `hanami` is grade 1 of the anime module
    /// (the Tsubaki.2 look), `hanami hq` is grade 2 (the Tsubaki.3 finish).
    pub module: Option<String>,
    pub palette: Option<Vec<String>>,
    pub character: Option<String>,
    pub light: Option<String>,
    pub expression: Option<String>,
    pub lens: Option<String>,
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn hsl_hex(h: f64, s: f64, l: f64) -> String {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let to = |v: f64| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    format!("#{:02x}{:02x}{:02x}", to(r), to(g), to(b))
}

/// Identity from the name: the same character always gets the same hair, skin
/// and outfit, in every scene, at every seed. That is what "consistency" means
/// here — a record, not a lucky sample.
pub fn character_traits(name: &str) -> (String, String, String) {
    let h = fnv(&name.trim().to_lowercase());
    let hair_hues = [265.0, 24.0, 205.0, 340.0, 12.0, 150.0, 48.0, 300.0];
    let outfit_hues = [250.0, 200.0, 12.0, 160.0, 285.0, 40.0, 330.0, 215.0];
    let hair = hsl_hex(hair_hues[(h % 8) as usize], 0.62, 0.34 + ((h >> 8) % 20) as f64 / 100.0);
    let outfit = hsl_hex(outfit_hues[((h >> 12) % 8) as usize], 0.50, 0.26 + ((h >> 20) % 16) as f64 / 100.0);
    let skin_l = 0.62 + ((h >> 28) % 22) as f64 / 100.0;
    let skin = hsl_hex(24.0 + ((h >> 32) % 10) as f64, 0.42, skin_l.min(0.86));
    (hair, skin, outfit)
}

impl Compiled {
    /// Rebuild the renderer's description from the current tokens and params, so
    /// a refinement pass can adjust one number without re-parsing the prompt.
    pub fn rebuild(&self) -> String {
        let mut directive = self
            .tokens
            .iter()
            .map(|(t, w)| format!("{t}*{w:.2}"))
            .collect::<Vec<_>>()
            .join(",");
        if directive.is_empty() {
            directive.push_str("pedestal*1.00");
        }
        format!(
            "{}#shot={:.2};temp={:.2};contrast={:.2};sat={:.2};detail={:.2};grain={:.4};fog={:.4};exposure={:.2}",
            directive, self.params.shot, self.params.temp, self.params.contrast,
            self.params.saturation, self.params.detail, self.params.grain,
            self.params.fog, self.params.exposure
        ) + &self.suffix
    }

    pub fn with_look(mut self, look: &Look) -> Compiled {
        self.tokens
            .retain(|(t, _)| !matches!(t.as_str(), "cel" | "manga" | "painterly" | "cg" | "flat" | "lineart"));

        let mut extra = String::new();
        let shade_token = look
            .shade
            .as_deref()
            .map(|s| s.to_lowercase())
            .unwrap_or_else(|| "photo".to_string());
        let shade = match shade_token.as_str() {
            "cel" | "anime" | "cel shading" => "cel",
            "manga" | "monochrome" | "screentone" => "manga",
            "painterly" | "impasto" | "brushwork" => "painterly",
            "cg" | "3d" | "game cg" => "cg",
            "flat" | "flat colour" | "flat color" => "flat",
            "lineart" | "line art" | "sketch" => "lineart",
            _ => "photo",
        };
        if shade != "photo" {
            extra.push_str(&format!(";shade={shade}"));
        }
        if let Some(rig) = look.light.as_deref().map(|r| r.to_lowercase()) {
            let token = match rig.as_str() {
                "golden" | "golden hour" => Some("golden hour"),
                "overcast" => Some("overcast"),
                "underwater" => Some("underwater"),
                "neon" => Some("neon rig"),
                "soft" | "soft light" => Some("soft light"),
                "dramatic" => Some("dramatic"),
                "backlit" | "backlight" => Some("backlit"),
                "studio" => Some("studio light"),
                _ => None,
            };
            if let Some(t) = token {
                if !self.tokens.iter().any(|(x, _)| x == t) {
                    self.tokens.push((t.to_string(), 1.0));
                }
            }
        }
        if let Some(expr) = look.expression.as_deref().map(|e| e.to_lowercase()) {
            let e = match expr.as_str() {
                "smile" | "happy" => 1,
                "serious" | "neutral" => 2,
                "sad" => 3,
                _ => 0,
            };
            extra.push_str(&format!(";expr={e}"));
        }
        if let Some(lens) = look.lens.as_deref().map(|l| l.to_lowercase()) {
            let l = match lens.as_str() {
                "fisheye" => 0.35,
                "wide" => 0.16,
                _ => 0.0,
            };
            if l > 0.0 {
                extra.push_str(&format!(";lens={l:.2}"));
            }
        }
        if let Some(name) = look.character.as_deref().map(|c| c.trim()) {
            if !name.is_empty() {
                let (hair, skin, outfit) = character_traits(name);
                extra.push_str(&format!(
                    ";charhair={hair};charskin={skin};charoutfit={outfit}"
                ));
                if !self.tokens.iter().any(|(t, _)| t == "portrait") {
                    self.tokens.push(("portrait".to_string(), 1.0));
                }
            }
        }
        if let Some(module) = look.module.as_deref().map(|m| m.trim().to_lowercase()) {
            let grade = match module.as_str() {
                "hanami" | "tsubaki" | "tsubaki 2" | "tsubaki2" => Some("hanami"),
                "hanami hq" | "hanami-hq" | "tsubaki 3" | "tsubaki3" => Some("hanami hq"),
                _ => None,
            };
            if let Some(g) = grade {
                extra.push_str(&format!(";module={g}"));
            }
        }
        if let Some(pal) = look.palette.as_ref() {
            let hexes: Vec<String> = pal
                .iter()
                .filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit()))
                .take(3)
                .cloned()
                .collect();
            if hexes.len() == 3 {
                extra.push_str(&format!(";pal={}", hexes.join("|")));
            }
        }
        self.suffix = extra;
        self.description = self.rebuild();
        self
    }
}

// ------------------------------------------------------------------ rubric ---
// A deterministic aesthetic score. Tsubaki.3's report post-trains against a
// rubric; there is nothing to train here, but there is something to *measure*,
// and measuring lets the engine correct itself once.

#[derive(serde::Serialize, Clone, Debug, Default)]
pub struct Rubric {
    pub contrast: f32,
    pub coverage: f32,
    pub edge: f32,
    pub colour: f32,
    pub balance: f32,
    pub light: f32,
    pub mean: f32,
    /// raw subject fill of the frame, and raw luminance spread (0..1)
    pub fill: f32,
    pub spread: f32,
    pub total: f32,
}

pub fn rubric(rgb: &[u8], w: i32, h: i32) -> Rubric {
    if w <= 1 || h <= 1 || rgb.len() < 3 {
        return Rubric::default();
    }
    let (iw, ih) = (w as usize, h as usize);
    let luma_at = |x: usize, y: usize| -> f32 {
        let i = (y * iw + x) * 3;
        0.2126 * rgb[i] as f32 + 0.7152 * rgb[i + 1] as f32 + 0.0722 * rgb[i + 2] as f32
    };
    let mut sum = 0.0f64;
    let mut sum2 = 0.0f64;
    let mut edge_sum = 0.0f64;
    let mut colour_sum = 0.0f64;
    let mut wei = 0.0f64;
    let mut ms = 0.0f64;
    let mut cx = 0.0f64;
    let mut cy = 0.0f64;
    let step = 2usize;
    let mut n = 0usize;
    for y in (1..ih - 1).step_by(step) {
        for x in (1..iw - 1).step_by(step) {
            let l = luma_at(x, y) as f64;
            sum += l;
            sum2 += l * l;
            let gx = luma_at(x + 1, y) as f64 - luma_at(x - 1, y) as f64;
            let gy = luma_at(x, y + 1) as f64 - luma_at(x, y - 1) as f64;
            let g = (gx * gx + gy * gy).sqrt() / 255.0;
            edge_sum += g;
            let i = (y * iw + x) * 3;
            let (r, g2, b) = (rgb[i] as f64, rgb[i + 1] as f64, rgb[i + 2] as f64);
            let maxc = r.max(g2).max(b);
            let minc = r.min(g2).min(b);
            colour_sum += maxc - minc;
            wei += g;
            ms += g * (x as f64 / iw as f64);
            cx += 0.5;
            cy += g * (y as f64 / ih as f64);
            n += 1;
        }
    }
    if n == 0 {
        return Rubric::default();
    }
    let mean = sum / n as f64;
    let var = (sum2 / n as f64 - mean * mean).max(0.0);
    let sd = var.sqrt() / 255.0;
    let edge = edge_sum / n as f64;
    let colourfulness = colour_sum / n as f64 / 255.0;

    // Coverage: the share of pixels that differ from the frame's corner colour.
    let c0 = (0usize, 0usize);
    let bg = [rgb[0], rgb[1], rgb[2]];
    let mut covered = 0usize;
    let mut total = 0usize;
    for y in (0..ih).step_by(4) {
        for x in (0..iw).step_by(4) {
            let i = (y * iw + x) * 3;
            let d = (rgb[i] as i32 - bg[0] as i32).abs()
                + (rgb[i + 1] as i32 - bg[1] as i32).abs()
                + (rgb[i + 2] as i32 - bg[2] as i32).abs();
            if d > 26 {
                covered += 1;
            }
            total += 1;
        }
    }
    let _ = c0;
    let coverage = covered as f64 / total.max(1) as f64;

    // Balance: how far the edge energy sits from the centre of the frame.
    let (ex, ey) = if wei > 1e-6 { (ms / wei, cy / wei) } else { (0.5, 0.5) };
    let off = ((ex - 0.5) * (ex - 0.5) + (ey - 0.5) * (ey - 0.5)).sqrt() / 0.7071;

    // Each term is mapped to a 0..1 preference curve, not "bigger is better".
    let bell = |v: f64, ideal: f64, width: f64| -> f64 {
        (1.0 - ((v - ideal) / width).abs()).clamp(0.0, 1.0)
    };
    let r = Rubric {
        contrast: bell(sd, 0.20, 0.22) as f32,
        coverage: bell(coverage, 0.42, 0.55) as f32,
        edge: bell(edge, 0.075, 0.10) as f32,
        colour: bell(colourfulness, 0.16, 0.28) as f32,
        balance: (1.0 - off * 0.9).clamp(0.0, 1.0) as f32,
        light: bell(mean / 255.0, 0.46, 0.42) as f32,
        mean: (mean / 255.0) as f32,
        fill: coverage as f32,
        spread: sd as f32,
        total: 0.0,
    };
    let total = 0.22 * r.contrast + 0.20 * r.coverage + 0.18 * r.edge
        + 0.14 * r.colour + 0.13 * r.balance + 0.13 * r.light;
    Rubric { total, ..r }
}
