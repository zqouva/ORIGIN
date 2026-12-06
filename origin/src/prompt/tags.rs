//! The lexicon, and the rule that binds an adjective to a noun.
//!
//! This is not a bag of tags. A property word binds to the *nearest noun* in its
//! clause (preferring a following noun on a tie), so
//!
//! ```text
//! long hair in a high ponytail with a large red bow
//! ```
//!
//! produces three separate bindings — `long`→hair, `high`→ponytail,
//! `large`/`red`→bow — instead of one lump of properties on the subject. The
//! binding survives into the intent graph, which is what lets the ponytail be a
//! child of the hair and the bow a child of the ponytail.
//!
//! Everything here is data plus one deterministic scan. There is no model and no
//! guessing: a word the tables do not contain is reported as unplaced, because a
//! word the system ignored is a fact about the system.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Character,
    Creature,
    /// A body part the grammar implies rather than the prompt naming it: a head,
    /// a torso. Not a figure, so it must not be counted as a second subject.
    Body,
    Hair,
    Accessory,
    Garment,
    Prop,
    Environment,
    Effect,
    Unknown,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Category::Character => "character",
            Category::Creature => "creature",
            Category::Body => "body",
            Category::Hair => "hair",
            Category::Accessory => "accessory",
            Category::Garment => "garment",
            Category::Prop => "prop",
            Category::Environment => "environment",
            Category::Effect => "effect",
            Category::Unknown => "unknown",
        }
    }

    /// Does this category have a body that structure synthesis can build?
    pub fn is_figure(self) -> bool {
        matches!(self, Category::Character | Category::Creature)
    }

    /// Categories that ride on a parent rather than standing in the frame.
    pub fn is_attachment(self) -> bool {
        matches!(
            self,
            Category::Hair | Category::Accessory | Category::Garment | Category::Effect
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttrKey {
    SkinTone,
    HairColor,
    HairLength,
    HairStyle,
    EyeColor,
    Color,
    Size,
    Material,
    Style,
    Lighting,
    Mood,
    Framing,
    Pose,
    Detail,
    Expression,
    Age,
}

impl AttrKey {
    pub fn as_str(self) -> &'static str {
        match self {
            AttrKey::SkinTone => "skin_tone",
            AttrKey::HairColor => "hair_color",
            AttrKey::HairLength => "hair_length",
            AttrKey::HairStyle => "hair_style",
            AttrKey::EyeColor => "eye_color",
            AttrKey::Color => "color",
            AttrKey::Size => "size",
            AttrKey::Material => "material",
            AttrKey::Style => "style",
            AttrKey::Lighting => "lighting",
            AttrKey::Mood => "mood",
            AttrKey::Framing => "framing",
            AttrKey::Pose => "pose",
            AttrKey::Detail => "detail",
            AttrKey::Expression => "expression",
            AttrKey::Age => "age",
        }
    }

    /// Keys that describe the frame rather than a subject.
    pub fn is_scene(self) -> bool {
        matches!(self, AttrKey::Lighting | AttrKey::Mood)
    }

    /// Keys that describe how the image is drawn rather than what is in it.
    pub fn is_style(self) -> bool {
        matches!(self, AttrKey::Style | AttrKey::Detail)
    }
}

pub struct Noun {
    pub phrase: &'static str,
    pub category: Category,
    /// The behavioural class. `girl`, `woman` and `knight` are all `character`:
    /// they share anatomy, and the surface word is kept in the clause text.
    pub canonical: &'static str,
}

pub const NOUNS: &[Noun] = &[
    // --- figures -----------------------------------------------------------
    n("girl", Category::Character, "character"),
    n("boy", Category::Character, "character"),
    n("woman", Category::Character, "character"),
    n("man", Category::Character, "character"),
    n("character", Category::Character, "character"),
    n("person", Category::Character, "character"),
    n("figure", Category::Character, "character"),
    // Plurals are listed rather than stemmed: a stemmer would also fold
    // `glasses` into `glass` and turn an accessory into a material.
    n("girls", Category::Character, "character"),
    n("boys", Category::Character, "character"),
    n("women", Category::Character, "character"),
    n("men", Category::Character, "character"),
    n("characters", Category::Character, "character"),
    n("people", Category::Character, "character"),
    n("figures", Category::Character, "character"),
    n("warrior", Category::Character, "character"),
    n("knight", Category::Character, "character"),
    n("witch", Category::Character, "character"),
    n("dancer", Category::Character, "character"),
    n("idol", Category::Character, "character"),
    n("princess", Category::Character, "character"),
    n("hunter", Category::Character, "character"),
    n("mage", Category::Character, "character"),
    n("creature", Category::Creature, "creature"),
    n("tiger", Category::Creature, "tiger"),
    n("lion", Category::Creature, "lion"),
    n("horse", Category::Creature, "horse"),
    n("deer", Category::Creature, "deer"),
    n("bear", Category::Creature, "bear"),
    n("rabbit", Category::Creature, "rabbit"),
    n("cat", Category::Creature, "creature"),
    n("dog", Category::Creature, "creature"),
    n("dragon", Category::Creature, "creature"),
    n("bird", Category::Creature, "creature"),
    n("wolf", Category::Creature, "creature"),
    n("fox", Category::Creature, "creature"),
    // --- hair --------------------------------------------------------------
    n("hair", Category::Hair, "hair"),
    n("ponytail", Category::Hair, "ponytail"),
    n("twintails", Category::Hair, "twintails"),
    n("twin tails", Category::Hair, "twintails"),
    n("braid", Category::Hair, "braid"),
    n("bun", Category::Hair, "bun"),
    n("bangs", Category::Hair, "bangs"),
    n("locks", Category::Hair, "locks"),
    n("strands", Category::Hair, "strands"),
    // --- accessories -------------------------------------------------------
    n("bow", Category::Accessory, "bow"),
    n("ribbon", Category::Accessory, "ribbon"),
    n("hat", Category::Accessory, "hat"),
    n("glasses", Category::Accessory, "glasses"),
    n("earring", Category::Accessory, "earring"),
    n("necklace", Category::Accessory, "necklace"),
    n("crown", Category::Accessory, "crown"),
    n("headband", Category::Accessory, "headband"),
    n("sword", Category::Accessory, "sword"),
    n("staff", Category::Accessory, "staff"),
    n("umbrella", Category::Accessory, "umbrella"),
    n("veil", Category::Accessory, "veil"),
    n("mask", Category::Accessory, "mask"),
    n("fox mask", Category::Accessory, "mask"),
    n("talisman", Category::Accessory, "talisman"),
    n("talismans", Category::Accessory, "talisman"),
    n("bandage", Category::Accessory, "bandage"),
    n("bandages", Category::Accessory, "bandage"),
    n("third eye", Category::Accessory, "third_eye"),
    n("thread", Category::Accessory, "thread"),
    n("threads", Category::Accessory, "thread"),
    n("sash", Category::Accessory, "sash"),
    n("belt", Category::Accessory, "belt"),
    n("bell", Category::Accessory, "bell"),
    n("conical hat", Category::Accessory, "hat"),
    n("straw hat", Category::Accessory, "hat"),
    // --- garments ----------------------------------------------------------
    n("jacket", Category::Garment, "jacket"),
    n("coat", Category::Garment, "coat"),
    n("dress", Category::Garment, "dress"),
    n("skirt", Category::Garment, "skirt"),
    n("shirt", Category::Garment, "shirt"),
    n("blouse", Category::Garment, "blouse"),
    n("cloak", Category::Garment, "cloak"),
    n("armor", Category::Garment, "armor"),
    n("scarf", Category::Garment, "scarf"),
    n("boots", Category::Garment, "boots"),
    n("gloves", Category::Garment, "gloves"),
    n("hoodie", Category::Garment, "hoodie"),
    n("uniform", Category::Garment, "uniform"),
    n("kimono", Category::Garment, "kimono"),
    n("robe", Category::Garment, "robe"),
    // --- props -------------------------------------------------------------
    n("cup", Category::Prop, "cup"),
    n("mug", Category::Prop, "mug"),
    n("book", Category::Prop, "book"),
    n("lantern", Category::Prop, "lantern"),
    n("lamp", Category::Prop, "lamp"),
    n("flower", Category::Prop, "flower"),
    n("balloon", Category::Prop, "balloon"),
    n("desk", Category::Prop, "desk"),
    n("table", Category::Prop, "table"),
    n("chair", Category::Prop, "chair"),
    n("window", Category::Prop, "window"),
    // --- structural objects ------------------------------------------------
    // These were reachable by the morphology grammars but not by the lexicon,
    // which meant `tree` and `building` were reported as unplaced and never
    // constructed. A word the system cannot bind is a word it cannot draw, so
    // the nouns the construction stage can actually grow are listed here.
    n("tree", Category::Prop, "tree"),
    n("trees", Category::Prop, "tree"),
    n("branch", Category::Prop, "branch"),
    n("branches", Category::Prop, "branch"),
    n("plant", Category::Prop, "plant"),
    n("bush", Category::Prop, "bush"),
    n("vine", Category::Prop, "vine"),
    n("coral", Category::Prop, "coral"),
    n("building", Category::Prop, "building"),
    n("buildings", Category::Prop, "building"),
    n("house", Category::Prop, "house"),
    n("tower", Category::Prop, "tower"),
    n("castle", Category::Prop, "castle"),
    n("bridge", Category::Prop, "bridge"),
    n("wall", Category::Prop, "wall"),
    n("door", Category::Prop, "door"),
    n("window", Category::Prop, "window"),
    n("vase", Category::Prop, "vase"),
    n("bottle", Category::Prop, "bottle"),
    n("bowl", Category::Prop, "bowl"),
    n("pot", Category::Prop, "pot"),
    n("jar", Category::Prop, "jar"),
    n("bucket", Category::Prop, "bucket"),
    n("chair", Category::Prop, "chair"),
    n("bed", Category::Prop, "bed"),
    n("shelf", Category::Prop, "shelf"),
    n("bench", Category::Prop, "bench"),
    // --- environments ------------------------------------------------------
    n("street", Category::Environment, "street"),
    n("city", Category::Environment, "city"),
    n("room", Category::Environment, "room"),
    n("forest", Category::Environment, "forest"),
    n("field", Category::Environment, "field"),
    n("beach", Category::Environment, "beach"),
    n("mountain", Category::Environment, "mountain"),
    n("sky", Category::Environment, "sky"),
    n("alley", Category::Environment, "alley"),
    n("interior", Category::Environment, "interior"),
    n("classroom", Category::Environment, "classroom"),
    n("rooftop", Category::Environment, "rooftop"),
    n("sea", Category::Environment, "sea"),
    n("desert", Category::Environment, "desert"),
    n("garden", Category::Environment, "garden"),
    // --- effects -----------------------------------------------------------
    n("rain", Category::Effect, "rain"),
    n("snow", Category::Effect, "snow"),
    n("smoke", Category::Effect, "smoke"),
    n("fog", Category::Effect, "fog"),
    n("sparkles", Category::Effect, "sparkles"),
    n("petals", Category::Effect, "petals"),
    n("glow", Category::Effect, "glow"),
];

const fn n(phrase: &'static str, category: Category, canonical: &'static str) -> Noun {
    Noun {
        phrase,
        category,
        canonical,
    }
}

pub struct Attr {
    pub phrase: &'static str,
    pub key: AttrKey,
    pub value: &'static str,
}

pub const ATTRS: &[Attr] = &[
    // --- skin --------------------------------------------------------------
    a("brown-skinned", AttrKey::SkinTone, "brown"),
    a("dark-skinned", AttrKey::SkinTone, "dark"),
    a("fair-skinned", AttrKey::SkinTone, "fair"),
    a("olive-skinned", AttrKey::SkinTone, "olive"),
    a("tanned skin", AttrKey::SkinTone, "tan"),
    a("brown skin", AttrKey::SkinTone, "brown"),
    a("dark skin", AttrKey::SkinTone, "dark"),
    a("pale skin", AttrKey::SkinTone, "pale"),
    // --- hair --------------------------------------------------------------
    a("waist-length", AttrKey::HairLength, "waist"),
    a("floor-length", AttrKey::HairLength, "floor"),
    a("long", AttrKey::HairLength, "long"),
    a("short", AttrKey::HairLength, "short"),
    a("medium length", AttrKey::HairLength, "medium"),
    a("high ponytail", AttrKey::HairStyle, "high_ponytail"),
    a("low ponytail", AttrKey::HairStyle, "low_ponytail"),
    a("side ponytail", AttrKey::HairStyle, "side_ponytail"),
    a("ponytail", AttrKey::HairStyle, "ponytail"),
    a("twintails", AttrKey::HairStyle, "twintails"),
    a("twin tails", AttrKey::HairStyle, "twintails"),
    a("braid", AttrKey::HairStyle, "braid"),
    a("bun", AttrKey::HairStyle, "bun"),
    a("bangs", AttrKey::HairStyle, "bangs"),
    a("bob", AttrKey::HairStyle, "bob"),
    a("pixie", AttrKey::HairStyle, "pixie"),
    a("hime cut", AttrKey::HairStyle, "hime"),
    // --- eyes --------------------------------------------------------------
    a("blue eyes", AttrKey::EyeColor, "blue"),
    a("red eyes", AttrKey::EyeColor, "red"),
    a("green eyes", AttrKey::EyeColor, "green"),
    a("golden eyes", AttrKey::EyeColor, "gold"),
    a("violet eyes", AttrKey::EyeColor, "violet"),
    // --- colour ------------------------------------------------------------
    a("red", AttrKey::Color, "red"),
    a("crimson", AttrKey::Color, "crimson"),
    a("scarlet", AttrKey::Color, "scarlet"),
    a("orange", AttrKey::Color, "orange"),
    a("amber", AttrKey::Color, "amber"),
    a("gold", AttrKey::Color, "gold"),
    a("golden", AttrKey::Color, "gold"),
    a("yellow", AttrKey::Color, "yellow"),
    a("green", AttrKey::Color, "green"),
    a("emerald", AttrKey::Color, "emerald"),
    a("teal", AttrKey::Color, "teal"),
    a("turquoise", AttrKey::Color, "turquoise"),
    a("cyan", AttrKey::Color, "cyan"),
    a("blue", AttrKey::Color, "blue"),
    a("indigo", AttrKey::Color, "indigo"),
    a("violet", AttrKey::Color, "violet"),
    a("purple", AttrKey::Color, "purple"),
    a("magenta", AttrKey::Color, "magenta"),
    a("pink", AttrKey::Color, "pink"),
    a("brown", AttrKey::Color, "brown"),
    a("black", AttrKey::Color, "black"),
    a("white", AttrKey::Color, "white"),
    a("grey", AttrKey::Color, "grey"),
    a("gray", AttrKey::Color, "grey"),
    a("silver", AttrKey::Color, "silver"),
    a("ivory", AttrKey::Color, "ivory"),
    // --- size --------------------------------------------------------------
    a("large", AttrKey::Size, "large"),
    a("big", AttrKey::Size, "large"),
    a("huge", AttrKey::Size, "huge"),
    a("giant", AttrKey::Size, "huge"),
    a("small", AttrKey::Size, "small"),
    a("tiny", AttrKey::Size, "tiny"),
    // --- material ----------------------------------------------------------
    a("ceramic", AttrKey::Material, "ceramic"),
    a("metal", AttrKey::Material, "metal"),
    a("wooden", AttrKey::Material, "wood"),
    a("wood", AttrKey::Material, "wood"),
    a("glass", AttrKey::Material, "glass"),
    a("silk", AttrKey::Material, "silk"),
    a("leather", AttrKey::Material, "leather"),
    a("denim", AttrKey::Material, "denim"),
    a("velvet", AttrKey::Material, "velvet"),
    a("translucent", AttrKey::Material, "translucent"),
    a("transparent", AttrKey::Material, "translucent"),
    a("sheer", AttrKey::Material, "translucent"),
    // --- style -------------------------------------------------------------
    a("cel shaded", AttrKey::Style, "cel"),
    a("line art", AttrKey::Style, "lineart"),
    a("pixel art", AttrKey::Style, "pixel"),
    a("oil painting", AttrKey::Style, "oil"),
    a("anime", AttrKey::Style, "anime"),
    a("manga", AttrKey::Style, "manga"),
    a("cel", AttrKey::Style, "cel"),
    a("watercolor", AttrKey::Style, "watercolor"),
    a("painterly", AttrKey::Style, "painterly"),
    a("photoreal", AttrKey::Style, "photoreal"),
    a("lineart", AttrKey::Style, "lineart"),
    a("sketch", AttrKey::Style, "sketch"),
    a("ink", AttrKey::Style, "ink"),
    a("flat", AttrKey::Style, "flat"),
    a("detailed", AttrKey::Detail, "detailed"),
    a("intricate", AttrKey::Detail, "intricate"),
    a("minimal", AttrKey::Detail, "minimal"),
    a("sparse", AttrKey::Detail, "sparse"),
    // --- lighting ----------------------------------------------------------
    a("golden hour", AttrKey::Lighting, "golden_hour"),
    a("rim light", AttrKey::Lighting, "rim"),
    a("soft light", AttrKey::Lighting, "soft"),
    a("moonlight", AttrKey::Lighting, "moonlight"),
    a("candlelight", AttrKey::Lighting, "candle"),
    a("backlit", AttrKey::Lighting, "backlit"),
    a("sunset", AttrKey::Lighting, "sunset"),
    a("sunrise", AttrKey::Lighting, "sunrise"),
    a("overcast", AttrKey::Lighting, "overcast"),
    a("noon", AttrKey::Lighting, "noon"),
    a("dusk", AttrKey::Lighting, "dusk"),
    a("dawn", AttrKey::Lighting, "dawn"),
    a("night", AttrKey::Lighting, "night"),
    a("neon", AttrKey::Lighting, "neon"),
    // --- mood --------------------------------------------------------------
    a("calm", AttrKey::Mood, "calm"),
    a("tense", AttrKey::Mood, "tense"),
    a("dreamy", AttrKey::Mood, "dreamy"),
    a("lonely", AttrKey::Mood, "lonely"),
    a("joyful", AttrKey::Mood, "joyful"),
    a("melancholic", AttrKey::Mood, "melancholic"),
    a("hopeful", AttrKey::Mood, "hopeful"),
    a("ominous", AttrKey::Mood, "ominous"),
    // --- framing -----------------------------------------------------------
    a("close up", AttrKey::Framing, "close_up"),
    a("close-up", AttrKey::Framing, "close_up"),
    a("full body", AttrKey::Framing, "full_body"),
    a("cowboy shot", AttrKey::Framing, "cowboy"),
    a("wide shot", AttrKey::Framing, "wide"),
    a("from above", AttrKey::Framing, "high_angle"),
    a("from below", AttrKey::Framing, "low_angle"),
    a("three quarter", AttrKey::Framing, "three_quarter"),
    a("portrait", AttrKey::Framing, "portrait"),
    // --- pose --------------------------------------------------------------
    a("dynamic", AttrKey::Pose, "dynamic"),
    a("static", AttrKey::Pose, "static"),
    a("action", AttrKey::Pose, "dynamic"),
    a("running", AttrKey::Pose, "running"),
    a("jumping", AttrKey::Pose, "jumping"),
    a("waving", AttrKey::Pose, "waving"),
    a("reaching", AttrKey::Pose, "reaching"),
    a("sitting", AttrKey::Pose, "sitting"),
    a("standing", AttrKey::Pose, "standing"),
    a("turning", AttrKey::Pose, "turning"),
    a("dancing", AttrKey::Pose, "dancing"),
    a("holding", AttrKey::Pose, "holding"),
    // --- modifiers the construction consumes --------------------------------
    // These are properties, not nouns: binding them keeps them out of the
    // unplaced list, and each one is read by an abstraction rather than being
    // recorded and ignored.
    a("pale complexion", AttrKey::SkinTone, "pale"),
    a("brown complexion", AttrKey::SkinTone, "brown"),
    a("dark complexion", AttrKey::SkinTone, "dark"),
    a("rainy", AttrKey::Mood, "rainy"),
    a("snowy", AttrKey::Mood, "snowy"),
    a("windy", AttrKey::Mood, "windy"),
    a("loose", AttrKey::Material, "loose"),
    a("baggy", AttrKey::Material, "loose"),
    a("tight", AttrKey::Material, "tight"),
    a("fitted", AttrKey::Material, "tight"),
    a("leafy", AttrKey::Material, "leafy"),
    a("bare", AttrKey::Material, "bare"),
    a("woven", AttrKey::Material, "woven"),
    a("straw", AttrKey::Material, "woven"),
    a("ceremonial", AttrKey::Material, "ceremonial"),
    a("silk", AttrKey::Material, "silk"),
    a("striped", AttrKey::Material, "striped"),
    a("matte", AttrKey::Material, "matte"),
    a("metallic", AttrKey::Material, "metallic"),
    a("hanami", AttrKey::Style, "hanami"),
    a("origami", AttrKey::Style, "origami"),
    a("gouache", AttrKey::Style, "gouache"),
    a("tall", AttrKey::Size, "tall"),
];

const fn a(phrase: &'static str, key: AttrKey, value: &'static str) -> Attr {
    Attr {
        phrase,
        key,
        value,
    }
}

/// Hue in degrees for a colour name. `None` for neutrals, which have no hue and
/// must not be given one by rounding.
pub fn hue_of(value: &str) -> Option<f32> {
    Some(match value {
        "red" => 4.0,
        "crimson" => 350.0,
        "scarlet" => 10.0,
        "orange" => 28.0,
        "amber" => 42.0,
        "gold" => 46.0,
        "yellow" => 55.0,
        "green" => 120.0,
        "emerald" => 150.0,
        "teal" => 175.0,
        "turquoise" => 174.0,
        "cyan" => 190.0,
        "blue" => 220.0,
        "indigo" => 248.0,
        "violet" => 275.0,
        "purple" => 290.0,
        "magenta" => 312.0,
        "pink" => 332.0,
        "brown" => 26.0,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bound {
    pub category: Category,
    pub noun: &'static str,
    pub at: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AttrBinding {
    pub key: AttrKey,
    pub value: &'static str,
    pub at: usize,
    /// Index into `ClauseFacts::nouns`, or `None` when the clause names no noun.
    pub noun: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClauseFacts {
    pub nouns: Vec<Bound>,
    pub attrs: Vec<AttrBinding>,
}

pub const STOPWORDS: &[&str] = &[
    "a", "an", "the", "in", "on", "at", "of", "to", "and", "or", "with", "her", "his", "their",
    "its", "very", "is", "are", "was", "were", "wearing", "holding", "behind", "front", "who",
    "that", "this", "into", "over", "under", "from", "by", "for", "while", "as", "looking", "up",
    "down", "out", "off", "herself", "himself", "pose", "scene", "background", "style", "shot",
];

/// Read one clause into nouns and bound attributes.
pub fn read(words: &[String]) -> ClauseFacts {
    let mut nouns: Vec<Bound> = Vec::new();
    let mut i = 0usize;
    while i < words.len() {
        match longest_noun(words, i) {
            Some((noun, len)) => {
                nouns.push(Bound {
                    category: noun.category,
                    noun: noun.canonical,
                    at: i,
                });
                i += len;
            }
            None => i += 1,
        }
    }

    let mut attrs: Vec<AttrBinding> = Vec::new();
    let mut i = 0usize;
    while i < words.len() {
        let Some((attr, len)) = longest_attr(words, i) else {
            i += 1;
            continue;
        };
        let noun = nearest_noun(&nouns, i);
        let category = noun.and_then(|k| nouns.get(k)).map(|b| b.category);

        let mut key = attr.key;
        match (key, category) {
            // A colour on hair is a hair colour; the same word elsewhere is just
            // a colour. This is the whole point of binding to a noun.
            (AttrKey::Color, Some(Category::Hair)) => key = AttrKey::HairColor,
            // Length only means something about hair.
            (AttrKey::HairLength, Some(Category::Hair)) => {}
            // An accessory noun *is* the style; the word "ponytail" is both.
            (AttrKey::HairStyle, None) => {}
            _ => {}
        }

        if key == AttrKey::HairLength && category != Some(Category::Hair) {
            i += len;
            continue;
        }

        attrs.push(AttrBinding {
            key,
            value: attr.value,
            at: i,
            noun,
        });
        i += len;
    }

    ClauseFacts { nouns, attrs }
}

/// A count word. Counts are read by `normalize::count_in`, so they are not
/// "unplaced": they carry a meaning the grammar consumes.
pub fn is_number(word: &str) -> bool {
    matches!(
        word,
        "one" | "two" | "three" | "four" | "five" | "six" | "single" | "both" | "pair"
    ) || word.parse::<u8>().is_ok()
}

/// Words the tables do not contain and that are not function words.
pub fn unplaced(words: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < words.len() {
        if let Some((_, len)) = longest_noun(words, i) {
            i += len;
            continue;
        }
        if let Some((_, len)) = longest_attr(words, i) {
            i += len;
            continue;
        }
        if !STOPWORDS.contains(&words[i].as_str())
            && !is_number(&words[i])
            && !out.contains(&words[i])
        {
            out.push(words[i].clone());
        }
        i += 1;
    }
    out
}

fn longest_noun(words: &[String], at: usize) -> Option<(&'static Noun, usize)> {
    let mut best: Option<(&'static Noun, usize)> = None;
    for n in NOUNS {
        if let Some(len) = phrase_at(words, at, n.phrase) {
            if best.map(|(_, b)| len > b).unwrap_or(true) {
                best = Some((n, len));
            }
        }
    }
    best
}

fn longest_attr(words: &[String], at: usize) -> Option<(&'static Attr, usize)> {
    let mut best: Option<(&'static Attr, usize)> = None;
    for a in ATTRS {
        if let Some(len) = phrase_at(words, at, a.phrase) {
            if best.map(|(_, b)| len > b).unwrap_or(true) {
                best = Some((a, len));
            }
        }
    }
    best
}

fn phrase_at(words: &[String], at: usize, phrase: &str) -> Option<usize> {
    let parts: Vec<&str> = phrase.split(' ').collect();
    if at + parts.len() > words.len() {
        return None;
    }
    for (k, p) in parts.iter().enumerate() {
        if words[at + k] != *p {
            return None;
        }
    }
    Some(parts.len())
}

/// Nearest noun to a property word, preferring the noun that follows it: in
/// English an attributive adjective precedes its noun.
fn nearest_noun(nouns: &[Bound], at: usize) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None;
    for (k, b) in nouns.iter().enumerate() {
        let d = if b.at >= at {
            b.at - at
        } else {
            at - b.at + 1
        };
        match best {
            Some((bd, _)) if bd <= d => {}
            _ => best = Some((d, k)),
        }
    }
    best.map(|(_, k)| k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        s.split_whitespace().map(|x| x.to_string()).collect()
    }

    #[test]
    fn attributes_bind_to_the_nearest_noun() {
        let f = read(&w("long hair in a high ponytail with a large red bow"));
        let nouns: Vec<&str> = f.nouns.iter().map(|b| b.noun).collect();
        assert_eq!(nouns, vec!["hair", "ponytail", "bow"]);

        let hair_len = f
            .attrs
            .iter()
            .find(|a| a.key == AttrKey::HairLength)
            .expect("long binds to hair");
        assert_eq!(hair_len.noun, Some(0));

        let style = f
            .attrs
            .iter()
            .find(|a| a.key == AttrKey::HairStyle)
            .expect("high ponytail is a style");
        assert_eq!(style.value, "high_ponytail");
        assert_eq!(style.noun, Some(1));

        let size = f.attrs.iter().find(|a| a.key == AttrKey::Size).unwrap();
        assert_eq!(size.noun, Some(2));
        let colour = f.attrs.iter().find(|a| a.key == AttrKey::Color).unwrap();
        assert_eq!((colour.value, colour.noun), ("red", Some(2)));
    }

    #[test]
    fn a_colour_on_hair_becomes_a_hair_colour() {
        let f = read(&w("silver hair"));
        let c = f.attrs.iter().find(|a| a.key == AttrKey::HairColor).unwrap();
        assert_eq!(c.value, "silver");
        assert!(f.attrs.iter().all(|a| a.key != AttrKey::Color));
    }

    #[test]
    fn hair_length_outside_hair_context_is_not_a_hair_length() {
        let f = read(&w("a short street"));
        assert!(f.attrs.iter().all(|a| a.key != AttrKey::HairLength));
    }

    #[test]
    fn longer_phrases_win_over_shorter_ones() {
        // "golden hour" must not also fire "gold".
        let f = read(&w("golden hour"));
        assert_eq!(f.attrs.len(), 1);
        assert_eq!(f.attrs[0].key, AttrKey::Lighting);
        assert_eq!(f.attrs[0].value, "golden_hour");
    }

    #[test]
    fn unknown_words_are_reported_not_dropped() {
        let u = unplaced(&w("a girl holding an obsidian locket"));
        assert_eq!(u, vec!["obsidian", "locket"]);
    }

    #[test]
    fn a_count_word_is_not_an_unknown_word() {
        assert!(unplaced(&w("two characters")).is_empty());
        assert!(is_number("two"));
        assert!(!is_number("obsidian"));
    }

    #[test]
    fn neutrals_have_no_hue() {
        assert!(hue_of("black").is_none());
        assert_eq!(hue_of("red"), Some(4.0));
    }
}
