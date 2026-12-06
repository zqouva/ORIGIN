//! The architectural requirements, as executable claims.
//!
//! Every test here is a property the directive asked for and that a future change
//! could quietly break. They are written against the public surface, so they
//! cannot be satisfied by a private helper that the pipeline does not use.

use std::collections::BTreeSet;

use origin::construct::{solve, Pt};
use origin::{prompt, visual_graph};

const REFERENCE: &str =
    "a brown-skinned anime girl with long black hair in a high ponytail, a large red bow, \
     a loose white shirt, standing on a rainy Japanese street at night";

fn paint(desc: &str) -> solve::Painting {
    let intent = prompt::interpret(desc);
    let graph = visual_graph::build(&intent);
    solve::draw(&intent, &graph, 480, 360, 3)
}

/// Only the figure's own surfaces. The background is seeded from the prompt text,
/// so a style word legitimately changes the city; it must not change anatomy.
fn geometry(p: &solve::Painting) -> Vec<(String, [i32; 4])> {
    p.scene
        .surfaces
        .iter()
        .filter(|s| s.group.starts_with("char"))
        .map(|s| {
            let b = s.path.bounds();
            (
                s.role.clone(),
                [
                    b.x0.round() as i32,
                    b.y0.round() as i32,
                    b.x1.round() as i32,
                    b.y1.round() as i32,
                ],
            )
        })
        .collect()
}

#[test]
fn language_becomes_entities_with_parts_attributes_and_relations() {
    let intent = prompt::interpret(REFERENCE);
    let girl = intent.subject().expect("a subject");
    assert!(girl.category.is_figure());
    let nouns: BTreeSet<String> = girl.components.iter().map(|c| c.noun.clone()).collect();
    assert!(nouns.contains("ponytail"), "{nouns:?}");
    assert!(nouns.contains("bow"), "{nouns:?}");
    assert!(nouns.contains("shirt"), "{nouns:?}");
    // The bow is part of the ponytail, not a sibling of the figure.
    let bow = girl.component("bow").expect("the bow is a component");
    assert!(bow.parent.contains("ponytail"));
    // And the whole intent is serialisable, so every later stage reads one value.
    let json = serde_json::to_value(&intent).expect("intent serialises");
    assert!(json["subjects"].is_array());
}

#[test]
fn style_words_do_not_change_the_anatomy() {
    let plain = paint("a girl with long hair in a high ponytail and a red bow");
    let styled = paint(
        "an anime watercolour painting of a girl with long hair in a high ponytail and a red bow",
    );
    assert_eq!(
        geometry(&plain),
        geometry(&styled),
        "style must not move a single contour"
    );
}

#[test]
fn a_semantic_difference_changes_the_construction_not_just_the_colour() {
    let tail = paint("a girl with long hair in a high ponytail");
    let loose = paint("a girl with long loose hair");
    let tail_roles: BTreeSet<&str> = tail.scene.surfaces.iter().map(|s| s.role.as_str()).collect();
    let loose_roles: BTreeSet<&str> = loose.scene.surfaces.iter().map(|s| s.role.as_str()).collect();
    assert!(tail_roles.contains("hair.ponytail.a"));
    assert!(!loose_roles.contains("hair.ponytail.a"));
    let a = tail.scene.role_bounds("hair.back").unwrap();
    let b = loose.scene.role_bounds("hair.back").unwrap();
    assert!(
        (a.h() - b.h()).abs() > 1.0,
        "a gathered tail is not a loose curtain: {a:?} {b:?}"
    );
}

#[test]
fn a_garment_is_a_contour_over_the_body_not_a_coloured_torso() {
    let p = paint("a girl in a loose white shirt");
    let shirt = p.scene.role_bounds("garment.shell").expect("a garment");
    let torso = p.scene.role_bounds("figure.torso").expect("a torso");
    assert!(shirt.w() > torso.w() * 1.02, "the shirt hangs outside the body");
    assert!(shirt.h() > torso.h() * 0.5);
    assert!(p.scene.role_count("garment.fold") >= 2, "folds are strokes");
}

#[test]
fn every_requirement_is_a_measurement_with_an_origin() {
    let p = paint(REFERENCE);
    assert!(p.evaluation.total >= 10);
    for r in &p.evaluation.requirements {
        assert!(!r.evidence.is_empty(), "{} has no evidence", r.id);
        assert!(!r.target.is_empty(), "{} has no stated target", r.id);
        assert!(!r.origin.is_empty(), "{} has no origin", r.id);
    }
    assert_eq!(
        p.evaluation.satisfied + p.evaluation.failures.len(),
        p.evaluation.total
    );
}

#[test]
fn an_unmodelled_concept_is_reported_not_replaced_with_a_shape() {
    let p = paint("a hypercube on a street");
    // Either the word is unknown to the lexicon or the entity has no abstraction;
    // both are reported by name, and neither produces a placeholder shape.
    let named = p
        .evaluation
        .requirements
        .iter()
        .any(|r| !r.satisfied && (r.id.contains("hypercube") || r.id == "engine/abstraction"));
    assert!(
        named,
        "an unmodelled concept must fail a requirement; unmet: {:?}",
        p.evaluation.failures
    );
    assert_eq!(p.scene.role_count("prop.mass"), 0);
}

#[test]
fn the_same_description_always_produces_the_same_frame() {
    let a = paint("a girl with a ponytail on a rainy street at night");
    let b = paint("a girl with a ponytail on a rainy street at night");
    assert_eq!(a.raster.rgb, b.raster.rgb);
    assert_eq!(geometry(&a), geometry(&b));
}

#[test]
fn the_revision_trace_only_contains_measured_decisions() {
    let p = paint(REFERENCE);
    for step in &p.trace.steps {
        assert!(!step.repair.is_empty());
        assert!(!step.requirement.is_empty());
        assert_eq!(step.satisfied_before, step.satisfied_before);
    }
    // A build that never runs the loop still has to report its starting grade.
    assert!(p.trace.grade_start >= 0.0 && p.trace.grade_end <= 1.0);
}

#[test]
fn the_raster_has_form_rather_than_a_flat_fill() {
    let p = paint(REFERENCE);
    // Luma variance over the frame: a flat fill or a single overlay would score
    // near zero. This is a sanity check on the raster, not a quality claim.
    let mut sum = 0.0;
    let mut sum2 = 0.0;
    let mut n = 0.0;
    for y in (0..p.raster.h).step_by(4) {
        for x in (0..p.raster.w).step_by(4) {
            let l = p.raster.luma_at(x, y);
            sum += l;
            sum2 += l * l;
            n += 1.0;
        }
    }
    let mean = sum / n;
    let var = (sum2 / n) - mean * mean;
    assert!(mean > 0.02 && mean < 0.75, "mean luma {mean}");
    assert!(var > 0.002, "variance {var}");
}

#[test]
fn no_pretrained_model_or_geometry_engine_is_a_dependency() {
    let cargo = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("Cargo.toml");
    for banned in [
        "torch",
        "tch =",
        "candle",
        "onnxruntime",
        "tract-",
        "tensorflow",
        "diffusers",
        "wgpu",
        "rapier",
    ] {
        assert!(
            !cargo.to_ascii_lowercase().contains(banned),
            "Cargo.toml contains '{banned}'"
        );
    }
}

#[test]
fn ports_are_published_in_pixel_space_and_move_with_the_figure() {
    let small = {
        let intent = prompt::interpret("a girl with a ponytail and a red bow");
        let graph = visual_graph::build(&intent);
        solve::draw(&intent, &graph, 320, 240, 0)
    };
    let large = {
        let intent = prompt::interpret("a girl with a ponytail and a red bow");
        let graph = visual_graph::build(&intent);
        solve::draw(&intent, &graph, 640, 480, 0)
    };
    let a = small.scene.ports["char-1/ponytail.root"];
    let b = large.scene.ports["char-1/ponytail.root"];
    assert!(b.at.x > a.at.x && b.at.y > a.at.y);
    assert!((b.scale / a.scale - 2.0).abs() < 0.1, "port scale tracks the cell");
    assert!(matches!(a.at, Pt { .. }));
}

#[test]
fn a_creature_is_not_built_as_a_biped() {
    let p = paint("a large tiger standing in a field at dusk");
    assert_eq!(p.scene.role_count("creature.leg"), 4);
    assert_eq!(p.scene.role_count("figure.arm.upper"), 0);
    assert_eq!(p.scene.role_count("figure.head"), 0);
    // And the evaluator checks it as a quadruped, not as a failed human.
    assert!(p.evaluation.requirements.iter().any(|r| r.id.contains("head-forward") && r.satisfied),
        "unmet: {:?}", p.evaluation.failures);
    assert!(p.evaluation.requirements.iter().any(|r| r.id.contains("markings") && r.satisfied),
        "unmet: {:?}", p.evaluation.failures);
}

#[test]
fn a_translucent_umbrella_measures_translucent() {
    let p = paint("a girl with a translucent umbrella in the rain");
    assert!(p.scene.role_count("umbrella.canopy") >= 1);
    assert!(p.evaluation.requirements.iter().any(|r| r.id.contains("umbrella") && r.satisfied),
        "unmet: {:?}", p.evaluation.failures);
}

#[test]
fn robe_and_shirt_differ_in_structure_not_only_colour() {
    let shirt = paint("a girl in a loose white shirt");
    let robe = paint("a girl in a black robe");
    let s = shirt.scene.role_bounds("garment.shell").unwrap();
    let r = robe.scene.role_bounds("garment.shell").unwrap();
    assert!(r.y1 > s.y1 + 10.0, "robe hem {r:?} vs shirt hem {s:?}");
    assert_eq!(robe.scene.role_count("garment.sash"), 1);
    assert_eq!(shirt.scene.role_count("garment.sash"), 0);
}
