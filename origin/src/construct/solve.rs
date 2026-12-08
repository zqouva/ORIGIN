//! From semantic intent to a scene: the solve stage.
//!
//! The semantic graph says *what* the frame must contain and how the parts relate.
//! This module decides *which abstraction* constructs each entity and *where its
//! ports land*, then emits surfaces. The decision is made from the entity's
//! category and its stated properties, and every decision is recorded with the
//! abstraction and version that made it, so a frame can be traced back to code
//! rather than to taste.

use std::time::Instant;

use crate::prompt::{AttrKey, Category, SemanticIntent, Subject};
use crate::visual_graph::VisualGraph;

use super::creature;
use super::curve::Pt;
use super::environment::{self, Env};
use super::evaluate::{evaluate, Evaluation};
use super::figure::{self, Controls, FigureSpec};
use super::paint::{Paint, Rgb};
use super::revise::{refine, Trace};
use super::{render, Cell, Path, Raster, Scene};

/// One build of the frame, before evaluation.
pub struct Draft {
    pub scene: Scene,
    pub parts: Vec<(String, String)>,
    pub notes: Vec<String>,
}

pub struct Painting {
    pub scene: Scene,
    pub raster: Raster,
    pub evaluation: Evaluation,
    pub trace: Trace,
    pub controls: Controls,
    /// (role, abstraction/version) for every surface group that was emitted.
    pub parts: Vec<(String, String)>,
    pub notes: Vec<String>,
    pub elapsed_ms: u128,
    pub builds: usize,
}

impl Painting {
    pub fn to_rgb(&self) -> crate::image::Rgb {
        crate::image::Rgb {
            w: self.raster.w,
            h: self.raster.h,
            data: self.raster.rgb.clone(),
        }
    }

    pub fn passes(&self) -> usize {
        self.evaluation.satisfied
    }
}

pub fn draw(
    intent: &SemanticIntent,
    graph: &VisualGraph,
    w: usize,
    h: usize,
    rounds: usize,
) -> Painting {
    let started = Instant::now();
    let mut controls = Controls::default();
    let (draft, raster, evaluation, trace) = refine(&mut controls, rounds, |c| {
        let draft = compose(intent, graph, c, w, h);
        let raster = render(&draft.scene);
        let evaluation = evaluate(&draft.scene, &raster, intent, graph);
        (draft, raster, evaluation)
    });
    let builds = trace.steps.len() + 1;
    Painting {
        scene: draft.scene,
        raster,
        evaluation,
        trace,
        controls,
        parts: draft.parts,
        notes: draft.notes,
        elapsed_ms: started.elapsed().as_millis(),
        builds,
    }
}

fn compose(
    intent: &SemanticIntent,
    graph: &VisualGraph,
    c: &Controls,
    w: usize,
    h: usize,
) -> Draft {
    let mut scene = Scene::new(w, h);
    let layout = super::igr::solve_layout(graph, 8);
    let env = Env::from_intent(intent);
    let mut parts = environment::build(&mut scene, &env);
    let mut notes: Vec<String> = Vec::new();

    let figures: Vec<&Subject> = intent
        .subjects
        .iter()
        .filter(|s| s.category.is_figure())
        .collect();
    let count = figures.len().max(1) as f32;
    for (i, subject) in figures.iter().enumerate() {
        let framing = intent.composition.framing;
        // Ground the figure on the environment's floor, then grow it upward from
        // there. Deriving the crown from the framing alone floated every subject
        // above the road whenever the framing was not full body.
        let feet = h as f32 * 0.90;
        let room = (feet - h as f32 * 0.03).max(h as f32 * 0.2);
        let target = (framing.figure_height() * h as f32)
            .min(room)
            * c.size
            * if count > 1.0 { 0.84 } else { 1.0 };
        let spread = w as f32 * 0.26;
        // A region the graph places is a normalised frame, so it is only an
        // improvement over the default spread when it actually moves the
        // subject off the default column; an unconstrained entity keeps its
        // hint at the frame centre, which would otherwise stack every figure
        // on top of the centred one.
        let placed = layout
            .regions
            .get(&subject.id)
            .copied()
            .filter(|r| (r.x + r.w * 0.5 - 0.5).abs() > 0.01 || count > 1.0);
        let cx = if let Some(r) = placed {
            (r.x + r.w * 0.5) * w as f32
        } else if count <= 1.0 {
            w as f32 * 0.46
        } else {
            w as f32 * 0.5 + (i as f32 - (count - 1.0) * 0.5) * spread
        };
        // Body plan by category: characters go to the biped figure, creatures
        // to the quadruped abstraction. (Previously both went to the biped,
        // so a cat was drawn as a standing humanoid — audit D1.)
        let (unit, shadow_rx) = if subject.category == Category::Creature {
            let size_mul = subject
                .attr(AttrKey::Size)
                .map(|a| match a.value.as_str() {
                    "huge" | "large" => 1.35,
                    "small" | "tiny" => 0.70,
                    _ => 1.0,
                })
                .unwrap_or(1.0);
            let by_width = w as f32 * 0.34 / creature::units_wide();
            let by_height = target * 0.52 / creature::units_tall();
            let unit = by_width
                .max(by_height)
                .mul_add(size_mul, 0.0)
                .min(w as f32 * 0.62 / creature::units_wide())
                .max(4.0);
            let origin = Pt::new(cx - unit * 1.95, feet - unit * creature::units_tall());
            let cparts = creature::build(
                &mut scene,
                creature::CreatureSpec {
                    id: &subject.id,
                    subject,
                    cell: Cell::new(origin, unit),
                },
            );
            parts.extend(cparts);
            notes.push(format!("{}: quadruped abstraction", subject.id));
            (unit, unit * 1.75)
        } else {
            let unit = (target / figure::units_tall()).max(4.0);
            let crown = feet - unit * figure::units_tall();
            let trace = figure::build(
                &mut scene,
                FigureSpec {
                    id: &subject.id,
                    subject,
                    cell: Cell::new(Pt::new(cx, crown), unit),
                    controls: c,
                },
            );
            parts.extend(trace.parts);
            notes.extend(trace.notes);
            (unit, unit * 0.62)
        };
        // A contact shadow on the ground plane: without one the figure reads as
        // a cut-out pasted over the street rather than standing on it.
        let shadow = Path::ellipse(
            Pt::new(cx, feet - unit * 0.05),
            shadow_rx,
            unit * 0.13,
        );
        scene.add(
            &subject.id,
            "figure.shadow",
            shadow,
            -70,
            Paint::flat(Rgb::hex("#05060a")).alpha(0.45),
        );
    }

    // Props rest on the highest piece of furniture in the frame, if there is one:
    // "a mug on a desk" is a spatial relationship, and the desk is what defines
    // the surface the mug stands on.
    let furniture_present = intent
        .subjects
        .iter()
        .any(|s| !s.category.is_figure() && furniture(&s.noun));
    let rest = furniture_present.then(|| h as f32 * 0.82 - h as f32 * 0.40 * 0.18);
    for subject in intent
        .subjects
        .iter()
        .filter(|s| !s.category.is_figure())
    {
        build_prop(&mut scene, subject, c, w, h, rest, &mut parts, &mut notes);
    }

    notes.extend(scene.notes.clone());
    Draft {
        scene,
        parts,
        notes,
    }
}

fn furniture(n: &str) -> bool {
    ["desk", "table", "shelf", "counter", "bed"]
        .iter()
        .any(|k| n.contains(k))
}

fn build_prop(
    scene: &mut Scene,
    subject: &Subject,
    c: &Controls,
    w: usize,
    h: usize,
    rest: Option<f32>,
    parts: &mut Vec<(String, String)>,
    notes: &mut Vec<String>,
) {
    let n = subject.noun.to_ascii_lowercase();
    let colour = environment::prop_colour(
        &n,
        subject.attr(AttrKey::Color).map(|a| a.value.as_str()),
    );
    let ground = if furniture(&n) {
        h as f32 * 0.82
    } else {
        rest.unwrap_or(h as f32 * 0.82)
    };
    let cx = w as f32 * if subject.importance > 0.6 { 0.46 } else { 0.55 };
    let size = subject
        .attr(AttrKey::Size)
        .map(|a| match a.value.as_str() {
            "huge" | "large" => 1.30,
            "tall" => 1.15,
            "small" => 0.80,
            "tiny" => 0.68,
            _ => 1.0,
        })
        .unwrap_or(1.0);
    let unit = h as f32 * 0.34 * c.size * size;

    if n.contains("mug") || n.contains("cup") || n.contains("teacup") {
        let cell = Cell::new(Pt::new(cx, ground - unit * 1.05), unit);
        environment::vessel(
            scene,
            &subject.id,
            cell,
            &[(0.52, 0.02), (0.66, 0.10), (0.70, 0.88), (0.56, 1.0)],
            colour,
        );
        let handle = Path::smooth(
            &[
                cell.at(0.66, 0.16),
                cell.at(0.98, 0.28),
                cell.at(0.92, 0.68),
                cell.at(0.62, 0.76),
            ],
            false,
            1.0,
        )
        .tapered(unit * 0.10, unit * 0.10);
        scene.add(
            &subject.id,
            "prop.handle",
            handle,
            39,
            Paint::flat(colour.darken(0.12)),
        );
        parts.push(("prop.mug".into(), "prop.vessel/1".into()));
    } else if n.contains("vase")
        || n.contains("pot")
        || n.contains("jar")
        || n.contains("bottle")
        || n.contains("urn")
    {
        let profile: &[(f32, f32)] = if n.contains("bottle") {
            &[(0.18, 0.0), (0.20, 0.30), (0.44, 0.52), (0.46, 0.94), (0.30, 1.0)]
        } else {
            &[(0.40, 0.02), (0.46, 0.28), (0.36, 0.66), (0.30, 0.92), (0.34, 1.0)]
        };
        let height = unit * if n.contains("bottle") { 1.5 } else { 1.1 };
        let cell = Cell::new(Pt::new(cx, ground - height), height);
        environment::vessel(scene, &subject.id, cell, profile, colour);
        parts.push(("prop.vessel".into(), "prop.vessel/1".into()));
    } else if n.contains("tower")
        || n.contains("building")
        || n.contains("skyscraper")
        || n.contains("house")
        || n.contains("block")
    {
        let bw = w as f32 * 0.22 * c.size;
        let bh = (h as f32 * 0.62 * c.size).min(ground - h as f32 * 0.04);
        let out = environment::massing(
            scene,
            &subject.id,
            Pt::new(cx, ground),
            bw,
            bh,
            colour,
            true,
            env_seed(&n),
        );
        parts.extend(out);
    } else if furniture(&n) {
        let out = environment::slab(
            scene,
            &subject.id,
            Pt::new(cx, ground),
            w as f32 * 0.46 * size,
            h as f32 * 0.40 * size,
            colour,
        );
        parts.push(("prop.slab".into(), "prop.slab/1".into()));
        let _ = out;
    } else if n.contains("tree") || n.contains("pine") || n.contains("oak") {
        let leafy = !subject
            .attr(AttrKey::Material)
            .map(|a| a.value.contains("bare"))
            .unwrap_or(false);
        let out = environment::tree(
            scene,
            Cell::new(Pt::new(cx, ground), h as f32 * 0.42 * c.size),
            leafy || !n.contains("bare"),
            env_seed(&n),
            &subject.id,
        );
        parts.extend(out);
    } else if n.contains("cloud") || n.contains("smoke") || n.contains("fog") {
        environment::unsupported(scene, &n);
        notes.push(format!("'{n}' is a volumetric form; no abstraction yet"));
    } else {
        environment::unsupported(scene, &n);
    }
}

fn env_seed(s: &str) -> u64 {
    let mut h: u64 = 0x9e37_79b9_7f4a_7c15;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

/// A one-line description of what a colour means, used by the report.
pub fn describe(c: Rgb) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (c.r * 255.0) as u8,
        (c.g * 255.0) as u8,
        (c.b * 255.0) as u8
    )
}

/// Category of entity, for reporters that only have the graph.
pub fn category_word(c: Category) -> &'static str {
    c.as_str()
}

#[cfg(test)]
mod dump {
    use super::*;
    use crate::prompt;

    #[test]
    fn write_reference_frames() {
        std::fs::create_dir_all("../renders/construct").ok();
        let prompts = [
            ("girl", "a brown-skinned anime girl, long hair in a high ponytail, large red bow, loose white shirt, a rainy Japanese city street at night"),
            ("girl-dusk", "a brown-skinned anime girl with long hair in a high ponytail, a red bow, a city street at dusk"),
            ("tree", "a leafy tree in a field at dusk"),
            ("street", "a rainy city street at night"),
            ("cat", "a cat sleeping on a wooden floor"),
        ];
        for (name, desc) in prompts {
            let intent = prompt::interpret(desc);
            let graph = crate::visual_graph::build(&intent);
            let p = draw(&intent, &graph, 640, 480, 3);
            if let Ok(png) = crate::image::encode_png(&p.to_rgb()) {
                std::fs::write(format!("../renders/construct/{name}.png"), png).ok();
            }
            eprintln!(
                "== {name}: {}/{} satisfied, {} surfaces, {} builds, {} ms",
                p.evaluation.satisfied,
                p.evaluation.total,
                p.scene.surfaces.len(),
                p.builds,
                p.elapsed_ms
            );
            for r in p.evaluation.requirements.iter().filter(|r| !r.satisfied) {
                eprintln!("   FAIL {} :: {} :: {}", r.id, r.target, r.evidence);
            }
            let steps: Vec<(String, bool)> = p
                .trace
                .steps
                .iter()
                .map(|s| (s.requirement.clone(), s.kept))
                .collect();
            eprintln!("   trace {steps:?} stuck {:?}", p.trace.stuck_on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt;

    fn paint(desc: &str, w: usize, h: usize) -> Painting {
        let intent = prompt::interpret(desc);
        let graph = crate::visual_graph::build(&intent);
        draw(&intent, &graph, w, h, 3)
    }

    #[test]
    fn the_same_description_paints_the_same_bytes() {
        let a = paint("a brown-skinned girl with a black ponytail and a red bow", 240, 180);
        let b = paint("a brown-skinned girl with a black ponytail and a red bow", 240, 180);
        assert_eq!(a.raster.rgb, b.raster.rgb);
        assert_eq!(a.scene.surfaces.len(), b.scene.surfaces.len());
    }

    #[test]
    fn a_different_description_paints_a_different_frame() {
        let a = paint("a girl with a high ponytail", 240, 180);
        let b = paint("a girl with loose hair", 240, 180);
        assert_ne!(a.raster.rgb, b.raster.rgb);
    }

    #[test]
    fn every_frame_is_evaluated_and_the_numbers_add_up() {
        let p = paint("a girl with long hair in a high ponytail, a red bow, a rainy street at night", 320, 240);
        assert!(p.evaluation.total > 8);
        assert_eq!(
            p.evaluation.satisfied + p.evaluation.failures.len(),
            p.evaluation.total
        );
        assert_eq!(p.parts.is_empty(), false);
    }

    #[test]
    fn a_tree_is_constructed_by_rewriting_not_by_a_profile() {
        let p = paint("a leafy tree in a field", 240, 180);
        assert!(p.scene.role_count("tree.branch") > 5);
        assert!(p.scene.role_count("tree.leaf") > 5);
    }

    #[test]
    fn an_unmodelled_concept_is_reported_instead_of_drawn() {
        let p = paint("a hypercube on a desk", 160, 120);
        // The lexicon does not bind "hypercube", so it is reported as an unmet
        // requirement naming the word. It is never replaced by a shape.
        assert!(p
            .evaluation
            .requirements
            .iter()
            .any(|r| r.id.contains("hypercube") && !r.satisfied));
        assert_eq!(p.scene.role_count("prop.mass"), 0);
        // The desk, which *is* modelled, is drawn.
        assert_eq!(p.scene.role_count("prop.slab"), 1);
    }
}
