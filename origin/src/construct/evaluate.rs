//! Semantic evaluation.
//!
//! Every requirement here is a predicate over the **constructed geometry** or
//! over what the rasteriser measured, and every one carries the numbers that made
//! it pass or fail. None of them is a generic image-quality score: a contrast
//! score cannot establish that a ponytail exists, so there is no contrast score.
//!
//! The list is derived from the prompt, not authored per prompt. Say "large red
//! bow" and a bow requirement appears; say nothing about hair and no hair-style
//! requirement is invented. Words the lexicon does not know become *failing*
//! requirements that name the word, which is the honest alternative to quietly
//! dropping them.

use serde::Serialize;

use crate::prompt::{AttrKey, Category, SemanticIntent};
use crate::visual_graph::VisualGraph;

use super::curve::Path;
use super::paint::{named, Rgb};
use super::{Raster, Scene};

#[derive(Clone, Debug, Serialize)]
pub struct Requirement {
    pub id: String,
    pub kind: &'static str,
    pub satisfied: bool,
    pub measured: f32,
    /// What the requirement was, in words, so a reader can disagree with it.
    pub target: String,
    /// How the number was obtained.
    pub evidence: String,
    /// The clause or attribute that produced it.
    pub origin: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Evaluation {
    pub requirements: Vec<Requirement>,
    pub satisfied: usize,
    pub total: usize,
    pub failures: Vec<String>,
}

impl Evaluation {
    pub fn grade(&self) -> f32 {
        if self.total == 0 {
            1.0
        } else {
            self.satisfied as f32 / self.total as f32
        }
    }

    pub fn first_failure(&self) -> Option<&Requirement> {
        self.requirements.iter().find(|r| !r.satisfied)
    }

    /// Error magnitude over the failed requirements. The revision loop compares
    /// this, not the grade, so a change that fixes nothing cannot look like
    /// progress.
    pub fn error(&self) -> f32 {
        self.requirements
            .iter()
            .filter(|r| !r.satisfied)
            .map(|r| r.measured.max(1.0))
            .sum()
    }
}

fn req(
    id: &str,
    kind: &'static str,
    satisfied: bool,
    measured: f32,
    target: &str,
    evidence: String,
    origin: &str,
) -> Requirement {
    Requirement {
        id: id.to_string(),
        kind,
        satisfied,
        measured,
        target: target.to_string(),
        evidence,
        origin: origin.to_string(),
    }
}

fn hue_gap(a: f32, b: f32) -> f32 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}

/// Whether a painted colour satisfies a colour word. Achromatic words are
/// compared on value, chromatic ones on hue: "black hair" is not a hue.
fn colour_ok(got: Rgb, want: Rgb) -> (bool, f32, &'static str) {
    if want.sat() < 0.14 || got.sat() < 0.14 {
        let d = (want.luma() - got.luma()).abs();
        (d < 0.20, d * 360.0, "value")
    } else {
        let d = hue_gap(got.hue(), want.hue());
        (d < 36.0, d, "hue")
    }
}

fn surface<'a>(scene: &'a Scene, role: &str) -> Option<&'a super::Surface> {
    scene.surfaces.iter().find(|s| s.role == role)
}

/// Fraction of `inner`'s area, sampled on a grid, that falls inside `outer`.
fn coverage_of(outer: &Path, inner: &Path, steps: usize) -> f32 {
    let b = inner.bounds();
    if b.is_empty() {
        return 0.0;
    }
    let mut inside = 0;
    let mut total = 0;
    for i in 0..steps {
        for j in 0..steps {
            let x = b.x0 + b.w() * (i as f32 + 0.5) / steps as f32;
            let y = b.y0 + b.h() * (j as f32 + 0.5) / steps as f32;
            let p = super::curve::Pt::new(x, y);
            if inner.contains(p) {
                total += 1;
                if outer.contains(p) {
                    inside += 1;
                }
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        inside as f32 / total as f32
    }
}

pub fn evaluate(
    scene: &Scene,
    raster: &Raster,
    intent: &SemanticIntent,
    graph: &VisualGraph,
) -> Evaluation {
    let mut requirements: Vec<Requirement> = Vec::new();
    let frame = scene.frame_area().max(1.0);

    for subject in intent
        .subjects
        .iter()
        .filter(|s| s.category.is_figure())
    {
        let g = subject.id.as_str();
        let Some(group) = scene.group_bounds(g) else {
            requirements.push(req(
                &format!("entity/{g}"),
                "presence",
                false,
                0.0,
                "the figure is constructed",
                "no surface was emitted for this subject".into(),
                &format!("subject '{}'", subject.noun),
            ));
            continue;
        };
        let share = group.area() / frame;
        requirements.push(req(
            &format!("entity/{g}"),
            "presence",
            true,
            share,
            "a constructed figure",
            format!(
                "{} surfaces over {:.0}x{:.0} px",
                scene.surfaces.iter().filter(|s| s.group == g).count(),
                group.w(),
                group.h()
            ),
            &format!("subject '{}'", subject.noun),
        ));
        requirements.push(req(
            &format!("composition/{g}/scale"),
            "composition",
            (0.06..0.86).contains(&share),
            share,
            "figure between 6% and 86% of the frame",
            format!("silhouette bbox is {:.1}% of the frame", share * 100.0),
            "the subject must read at frame scale",
        ));
        requirements.push(req(
            &format!("composition/{g}/in-frame"),
            "composition",
            group.x0 > -4.0
                && group.y0 > -4.0
                && group.x1 < scene.w as f32 + 4.0
                && group.y1 < scene.h as f32 + 4.0,
            group.y1.min(scene.h as f32) - group.y0.max(0.0),
            "the construction stays inside the frame",
            format!(
                "bbox {:.0},{:.0} .. {:.0},{:.0} in {}x{}",
                group.x0, group.y0, group.x1, group.y1, scene.w, scene.h
            ),
            "framing",
        ));

        // Anatomical completeness, counted from roles rather than assumed.
        // Body-plan specific: a quadruped is checked as a quadruped (4 legs,
        // head forward of the body), not failed for lacking biped arms.
        if subject.category == Category::Creature {
            let legs = scene.role_count("creature.leg");
            let eyes = scene.role_count("creature.eye");
            requirements.push(req(
                &format!("anatomy/{g}/limbs"),
                "structure",
                legs == 4 && eyes >= 1,
                (legs + eyes) as f32,
                "4 legs and a visible eye (quadruped plan)",
                format!("{legs} legs, {eyes} eyes"),
                "creature.quadruped/1",
            ));
            if let (Some(head), Some(body)) = (
                scene.role_bounds("creature.head"),
                scene.role_bounds("creature.body"),
            ) {
                requirements.push(req(
                    &format!("anatomy/{g}/head-forward"),
                    "structure",
                    head.center().x > body.center().x + body.w() * 0.15,
                    head.center().x - body.center().x,
                    "the head is at the front of the body",
                    format!(
                        "head centre {:.0} px, body centre {:.0} px",
                        head.center().x,
                        body.center().x
                    ),
                    "creature.quadruped/1",
                ));
            }
            let noun_l = subject.noun.to_ascii_lowercase();
            if noun_l.contains("tiger") || noun_l.contains("cat") || noun_l.contains("lion") {
                let marks = scene.role_count("creature.marking");
                requirements.push(req(
                    &format!("anatomy/{g}/markings"),
                    "appearance",
                    marks >= 3,
                    marks as f32,
                    "species markings are constructed",
                    format!("{marks} marking surfaces"),
                    "creature.marking/1",
                ));
            }
        } else {
            let arms = scene.role_count("figure.arm.upper");
            let legs = scene.role_count("figure.leg");
            let eyes = scene.role_count("figure.eye");
            requirements.push(req(
                &format!("anatomy/{g}/limbs"),
                "structure",
                arms == 2 && legs == 2 && eyes == 2,
                (arms + legs + eyes) as f32,
                "2 arms, 2 legs, 2 eyes",
                format!("{arms} upper arms, {legs} legs, {eyes} eyes"),
                "figure.anatomy/1",
            ));
            let hands = scene.role_count("figure.hand");
            let shoes = scene.role_count("figure.shoe");
            requirements.push(req(
                &format!("anatomy/{g}/hands-feet"),
                "structure",
                hands == 2 && shoes == 2,
                (hands + shoes) as f32,
                "2 hands and 2 feet (contours, not limb endpoints)",
                format!("{hands} hands, {shoes} feet"),
                "figure.anatomy/1",
            ));
        }
        if let (Some(a), Some(b)) = (
            scene.role_bounds("figure.arm.upper"),
            scene.group_bounds(g),
        ) {
            let _ = b;
            requirements.push(req(
                &format!("anatomy/{g}/arms-separate"),
                "structure",
                a.x0 < group.center().x && a.x1 > group.center().x,
                a.w(),
                "the two arms are on opposite sides of the spine",
                format!("arm band {:.0}..{:.0} px, spine at {:.0}", a.x0, a.x1, group.center().x),
                "figure.anatomy/1",
            ));
        }
        if let (Some(head), Some(torso)) = (
            scene.role_bounds("figure.head"),
            scene.role_bounds("figure.torso"),
        ) {
            requirements.push(req(
                &format!("anatomy/{g}/head-above"),
                "order",
                head.y0 < torso.y0 && head.y1 <= torso.y0 + (torso.h() * 0.35),
                torso.y0 - head.y0,
                "head above the torso",
                format!(
                    "head {:.0}..{:.0}, torso starts {:.0}",
                    head.y0, head.y1, torso.y0
                ),
                "implied anatomy",
            ));
        }

        // Hair. The style decides the requirement; a ponytail asked for is not
        // satisfied by a loose mass of the same colour.
        let styles: Vec<String> = subject
            .of(Category::Hair)
            .iter()
            .map(|c| c.noun.clone())
            .chain(
                subject
                    .attr(AttrKey::HairStyle)
                    .map(|a| vec![a.value.clone()])
                    .unwrap_or_default(),
            )
            .collect();
        let wants_tail = styles
            .iter()
            .any(|s| s.contains("ponytail") || s.contains("twin") || s.contains("braid"));
        if has_hair(subject) {
            let cap = scene.role_bounds("hair.cap");
            requirements.push(req(
                &format!("hair/{g}/mass"),
                "presence",
                cap.is_some(),
                cap.map(|c| c.area()).unwrap_or(0.0),
                "a hair mass over the skull",
                cap.map(|c| format!("cap {:.0}x{:.0} px", c.w(), c.h()))
                    .unwrap_or_else(|| "no hair surface".into()),
                "hair.mass/1",
            ));
            if let (Some(cap), Some(head)) = (cap, scene.role_bounds("figure.head")) {
                let overlap = cap.overlap(head) / head.area().max(1.0);
                // A skull is taller than the hair that covers it, so "the hair is
                // on the head" is two facts: it starts at or above the crown, and
                // it covers a real share of the head rather than a band across it.
                let at_crown = cap.y0 <= head.y0 + head.h() * 0.12;
                requirements.push(req(
                    &format!("hair/{g}/on-head"),
                    "attachment",
                    at_crown && overlap > 0.25,
                    overlap,
                    "the hair starts at the crown and covers the skull",
                    format!(
                        "cap top {:.0} px vs crown {:.0} px; {:.0}% of the head bbox covered",
                        cap.y0,
                        head.y0,
                        overlap * 100.0
                    ),
                    "hair surrounds the head",
                ));
            }
            if wants_tail {
                let tail = scene.role_bounds("hair.ponytail.a");
                let root = scene.ports.get(&format!("{g}/ponytail.root")).copied();
                requirements.push(req(
                    &format!("hair/{g}/ponytail"),
                    "presence",
                    tail.is_some(),
                    tail.map(|t| t.h()).unwrap_or(0.0),
                    "a gathered tail",
                    tail.map(|t| format!("tail {:.0} px long, root {:?}", t.h(), root.map(|p| p.at)))
                        .unwrap_or_else(|| "no tail was emitted".into()),
                    "the stated hair style",
                ));
                if let (Some(tail), Some(torso)) = (tail, scene.role_bounds("figure.torso")) {
                    let share = tail.overlap(torso) / tail.area().max(1.0);
                    requirements.push(req(
                        &format!("hair/{g}/tail-distinct"),
                        "structure",
                        share < 0.55,
                        share,
                        "the tail reads clear of the torso",
                        format!("{:.0}% of the tail overlaps the torso bbox", share * 100.0),
                        "a long hair mass must read clear of the body",
                    ));
                }
            }
            if let Some(want) = subject
                .attr(AttrKey::HairColor)
                .and_then(|a| named(&a.value))
            {
                if let Some(s) = surface(scene, "hair.cap") {
                    let (ok, d, by) = colour_ok(s.paint.fill, want);
                    requirements.push(req(
                        &format!("hair/{g}/colour"),
                        "colour",
                        ok,
                        d,
                        &format!("hair the colour requested ({by})"),
                        format!("painted #{:02x}{:02x}{:02x}", (s.paint.fill.r * 255.0) as u8, (s.paint.fill.g * 255.0) as u8, (s.paint.fill.b * 255.0) as u8),
                        "the hair colour in the prompt",
                    ));
                }
            }
        }

        if let Some(want) = subject
            .attr(AttrKey::SkinTone)
            .and_then(|a| crate::construct::paint::skin(&a.value))
        {
            if let Some(s) = surface(scene, "figure.head") {
                let (ok, d, by) = colour_ok(s.paint.fill, want.0);
                requirements.push(req(
                    &format!("skin/{g}"),
                    "colour",
                    ok,
                    d,
                    &format!("the requested skin tone ({by})"),
                    format!("face base luma {:.2}, requested {:.2}", s.paint.fill.luma(), want.0.luma()),
                    "the skin tone in the prompt",
                ));
            }
        }

        // Garment: covers the torso, does not reach the skull, moves with the
        // body because it is built over it.
        if let Some(garment) = subject.of(Category::Garment).first() {
            // The shell role is garment.shell for every cut; garment.shirt is
            // accepted as a legacy fallback.
            let shell_of = |role: &str| surface(scene, role).map(|s| &s.path);
            if let (Some(shirt), Some(torso)) = (
                shell_of("garment.shell").or_else(|| shell_of("garment.shirt")),
                surface(scene, "figure.torso").map(|s| &s.path),
            ) {
                let cover = coverage_of(shirt, torso, 14);
                requirements.push(req(
                    &format!("garment/{g}/covers"),
                    "coverage",
                    cover > 0.75,
                    cover,
                    "the garment covers the torso",
                    format!("{:.0}% of the torso is inside the garment contour", cover * 100.0),
                    &format!("garment '{}'", garment.noun),
                ));
                if let Some(head) = surface(scene, "figure.head").map(|s| &s.path) {
                    let on_head = coverage_of(shirt, head, 10);
                    requirements.push(req(
                        &format!("garment/{g}/off-head"),
                        "coverage",
                        on_head < 0.12,
                        on_head,
                        "the garment does not cover the face",
                        format!("{:.0}% of the head is inside the garment", on_head * 100.0),
                        &format!("garment '{}'", garment.noun),
                    ));
                }
                if let Some(want) = garment
                    .attributes
                    .get(&AttrKey::Color)
                    .and_then(|a| named(&a.value))
                {
                    if let Some(s) = surface(scene, "garment.shell").or_else(|| surface(scene, "garment.shirt")) {
                        let (ok, d, by) = colour_ok(s.paint.fill, want);
                        requirements.push(req(
                            &format!("garment/{g}/colour"),
                            "colour",
                            ok,
                            d,
                            &format!("the garment colour requested ({by})"),
                            format!("painted luma {:.2}", s.paint.fill.luma()),
                            &format!("garment colour '{}'", garment.attributes[&AttrKey::Color].value),
                        ));
                    }
                }
            }
        }

        // Accessories.
        for acc in subject.of(Category::Accessory) {
            if acc.noun.contains("bow") || acc.noun.contains("ribbon") {
                let lobes = scene.role_count("bow.lobe");
                requirements.push(req(
                    &format!("accessory/{g}/bow"),
                    "presence",
                    lobes == 2,
                    lobes as f32,
                    "a tied bow with two lobes",
                    format!(
                        "{lobes} lobes{}",
                        scene
                            .role_bounds("bow.lobe")
                            .map(|b| format!(", {:.0}x{:.0} px", b.w(), b.h()))
                            .unwrap_or_default()
                    ),
                    &format!("accessory '{}'", acc.noun),
                ));
                if let (Some(bow), Some(root)) = (
                    scene.ports.get(&format!("{g}/bow")),
                    scene.ports.get(&format!("{g}/ponytail.root")),
                ) {
                    let d = bow.at.dist(root.at);
                    requirements.push(req(
                        &format!("accessory/{g}/bow-attached"),
                        "attachment",
                        d < root.scale * 0.8,
                        d,
                        "the bow is tied at the tail root",
                        format!("{:.1} px from the tail root (unit {:.0} px)", d, root.scale),
                        "a bow belongs to the ponytail",
                    ));
                }
                if let Some(want) = acc.attributes.get(&AttrKey::Color).and_then(|a| named(&a.value)) {
                    if let Some(s) = surface(scene, "bow.lobe") {
                        let (ok, d, by) = colour_ok(s.paint.fill, want);
                        requirements.push(req(
                            &format!("accessory/{g}/bow-colour"),
                            "colour",
                            ok,
                            d,
                            &format!("the bow colour requested ({by})"),
                            format!("painted hue {:.0} deg", s.paint.fill.hue()),
                            &format!("accessory colour '{}'", acc.attributes[&AttrKey::Color].value),
                        ));
                    }
                }
            } else if acc.noun.to_ascii_lowercase().contains("umbrella") {
                // Presence is counted from surfaces; translucency is read from
                // the canopy paint that was actually emitted.
                let canopy = surface(scene, "umbrella.canopy");
                let ribs = scene.role_count("umbrella.rib");
                let translucent = acc
                    .attributes
                    .get(&AttrKey::Material)
                    .map(|a| {
                        let v = a.value.to_ascii_lowercase();
                        v.contains("translucent") || v.contains("transparent") || v.contains("sheer")
                    })
                    .unwrap_or(false);
                let alpha = canopy.map(|s| s.paint.alpha).unwrap_or(1.0);
                let alpha_ok = if translucent { alpha < 0.70 } else { alpha >= 0.70 };
                requirements.push(req(
                    &format!("accessory/{g}/umbrella"),
                    "presence",
                    canopy.is_some() && ribs >= 3 && alpha_ok,
                    ribs as f32,
                    if translucent {
                        "a translucent umbrella canopy with ribs"
                    } else {
                        "an umbrella canopy with ribs"
                    },
                    format!(
                        "{} canopy, {ribs} ribs, paint alpha {alpha:.2}",
                        if canopy.is_some() { "a" } else { "no" }
                    ),
                    &format!("accessory '{}'", acc.noun),
                ));
            }
        }
    }

    // Weather and lighting, measured on the raster, not asserted by the operator.
    let rain_share = raster.coverage.get("rain.streak").copied().unwrap_or(0.0);
    let wants_rain = intent
        .scene
        .effects
        .iter()
        .any(|e| e.contains("rain"))
        || intent.source.to_ascii_lowercase().contains("rain");
    requirements.push(req(
        "weather/rain",
        "weather",
        if wants_rain {
            rain_share > 0.004
        } else {
            rain_share < 0.004
        },
        rain_share,
        if wants_rain {
            "rain is visible in the frame"
        } else {
            "no rain when none was asked for"
        },
        format!("streaks cover {:.2}% of the frame", rain_share * 100.0),
        "the weather in the description",
    ));
    if intent.scene.lighting.iter().any(|l| l.contains("night"))
        || intent.source.to_ascii_lowercase().contains("night")
    {
        let mean = raster.mean_luma();
        requirements.push(req(
            "lighting/night",
            "lighting",
            mean < 0.46,
            mean,
            "the frame is lit like night",
            format!("mean luma {mean:.3}"),
            "the lighting in the description",
        ));
    }

    // Anything the lexicon or the engine could not represent fails here, by name.
    for word in &intent.unplaced {
        requirements.push(req(
            &format!("lexicon/{word}"),
            "vocabulary",
            false,
            1.0,
            "every noun in the description is represented",
            "the lexicon has no binding for this word".into(),
            "prompt word",
        ));
    }
    for note in &scene.notes {
        if note.contains("no construction abstraction") {
            requirements.push(req(
                "engine/abstraction",
                "vocabulary",
                false,
                1.0,
                "every entity has a construction abstraction",
                note.clone(),
                "solve",
            ));
        }
    }

    // Graph constraints: the ones that are checkable on the construction are
    // checked, so the graph is not decoration.
    let figures = graph.figures().len() as u32;
    if figures > 1 {
        let built = intent
            .subjects
            .iter()
            .filter(|s| s.category.is_figure() && scene.group_bounds(&s.id).is_some())
            .count() as u32;
        requirements.push(req(
            "graph/figure-count",
            "structure",
            built >= figures,
            built as f32,
            "every figure in the graph is constructed",
            format!("{built} of {figures} figures built"),
            "visual graph",
        ));
    }

    let satisfied = requirements.iter().filter(|r| r.satisfied).count();
    let failures = requirements
        .iter()
        .filter(|r| !r.satisfied)
        .map(|r| r.id.clone())
        .collect();
    Evaluation {
        total: requirements.len(),
        satisfied,
        failures,
        requirements,
    }
}

fn has_hair(subject: &crate::prompt::Subject) -> bool {
    !subject.of(Category::Hair).is_empty()
        || subject.attr(AttrKey::HairColor).is_some()
        || subject.attr(AttrKey::HairStyle).is_some()
        || subject.attr(AttrKey::HairLength).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt;

    fn rendered(desc: &str) -> (Scene, Raster, Evaluation) {
        let intent = prompt::interpret(desc);
        let graph = crate::visual_graph::build(&intent);
        let mut scene = Scene::new(320, 240);
        let cell = super::super::Cell::new(super::super::Pt::new(150.0, 12.0), 34.0);
        if let Some(subject) = intent.subject() {
            super::super::figure::build(
                &mut scene,
                super::super::figure::FigureSpec {
                    id: &subject.id,
                    subject,
                    cell,
                    controls: &super::super::figure::Controls::default(),
                },
            );
        }
        let raster = super::super::render(&scene);
        let ev = evaluate(&scene, &raster, &intent, &graph);
        (scene, raster, ev)
    }

    #[test]
    fn a_requested_ponytail_is_checked_not_assumed() {
        let (_, _, ev) = rendered("a girl with long hair in a high ponytail");
        let r = ev
            .requirements
            .iter()
            .find(|r| r.id.ends_with("/ponytail"))
            .expect("a ponytail requirement");
        assert!(r.satisfied, "{}", r.evidence);
        let (_, _, loose) = rendered("a girl with long loose hair");
        assert!(!loose
            .requirements
            .iter()
            .any(|r| r.id.ends_with("/ponytail")));
    }

    #[test]
    fn every_requirement_carries_evidence_and_an_origin() {
        let (_, _, ev) = rendered("a brown-skinned girl with a black ponytail and a red bow");
        assert!(ev.total > 5);
        for r in &ev.requirements {
            assert!(!r.evidence.is_empty(), "{} has no evidence", r.id);
            assert!(!r.origin.is_empty(), "{} has no origin", r.id);
        }
    }

    #[test]
    fn an_unknown_word_fails_by_name() {
        let (_, _, ev) = rendered("a girl holding a quuxblade");
        assert!(ev
            .requirements
            .iter()
            .any(|r| r.id.contains("quuxblade") && !r.satisfied));
    }

    #[test]
    fn rain_absent_from_the_description_is_a_failed_requirement_when_drawn() {
        let mut scene = Scene::new(64, 64);
        scene.add(
            "scene/rain",
            "rain.streak",
            Path::rect(0.0, 0.0, 64.0, 64.0),
            0,
            super::super::paint::Paint::flat(Rgb::hex("#ffffff")),
        );
        let raster = super::super::render(&scene);
        let intent = prompt::interpret("a girl in a room");
        let graph = crate::visual_graph::build(&intent);
        let ev = evaluate(&scene, &raster, &intent, &graph);
        let rain = ev.requirements.iter().find(|r| r.id == "weather/rain").unwrap();
        assert!(!rain.satisfied);
    }
}
