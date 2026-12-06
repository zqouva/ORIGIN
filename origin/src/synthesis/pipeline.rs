//! The generation pipeline, end to end.
//!
//! ```text
//!   prompt  ->  intent  ->  graph  ->  plan
//!                                       |
//!                            structure synthesis
//!                                       |
//!                        appearance paint + refinement
//!                                       |
//!                                    raster
//! ```
//!
//! This module is the only place that decides the order. It owns the revision
//! loop's inputs (structure + knobs), not its policy: refinement decides what to
//! change and appearance decides what it looks like.

use std::collections::BTreeMap;

use crate::composition::{plan, CompositionPlan};
use crate::prompt::SemanticIntent;
use crate::visual_graph::VisualGraph;

use super::refinement::{refine, RefinementReport};
use super::structure::construction::{construct_with, default_knobs, Knobs};
use super::structure::Structure;
use super::style::{style_from, Painted, Style};

#[derive(Clone, Debug)]
pub struct Rendered {
    pub structure: Structure,
    pub painted: Painted,
    pub refinement: RefinementReport,
    pub notes: Vec<String>,
    pub grammars: Vec<(String, String)>,
}

/// Build and paint one frame. No I/O and no persistence: the caller decides
/// whether the result is worth recording.
pub fn render(
    intent: &SemanticIntent,
    graph: &VisualGraph,
    plan: &CompositionPlan,
    style: &Style,
    knobs: &Knobs,
    rounds: usize,
) -> Rendered {
    let seed = seed_for(intent);
    let built = construct_with(intent, graph, plan, knobs);
    let notes = built.notes.clone();
    let grammars = built.grammars.clone();
    let initial = built.structure;
    let (structure, painted, refinement) = refine(
        intent,
        graph,
        plan,
        style,
        initial,
        knobs.clone(),
        |k| construct_with(intent, graph, plan, k).structure,
        rounds,
    );
    let _ = seed;
    Rendered {
        structure,
        painted,
        refinement,
        notes,
        grammars,
    }
}

/// The whole front half plus the raster, from a description.
pub fn run(description: &str, width: usize, height: usize, look: &serde_json::Value) -> Frame {
    let intent = crate::prompt::interpret(description);
    let graph = crate::visual_graph::build(&intent);
    let frame = crate::composition::layout::Frame::new(width, height);
    let plan = plan(&graph, frame);
    let style = style_from(&intent, look);
    let knobs = default_knobs();
    let rendered = render(&intent, &graph, &plan, &style, &knobs, 3);
    Frame {
        intent,
        graph,
        plan,
        style,
        rendered,
    }
}

pub struct Frame {
    pub intent: SemanticIntent,
    pub graph: VisualGraph,
    pub plan: CompositionPlan,
    pub style: Style,
    pub rendered: Rendered,
}

/// Deterministic seed from the intent's own text and style words.
pub fn seed_for(intent: &SemanticIntent) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in intent.source.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    for s in &intent.style.names {
        for b in s.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x1000_0000_01b3);
        }
    }
    h
}

/// Knobs seeded from acquired knowledge. Retrieval only supplies a starting point;
/// the measured result still decides whether it is kept.
pub fn seed_knobs(base: &Knobs, stored: Option<&BTreeMap<String, f32>>) -> Knobs {
    let mut k = base.clone();
    if let Some(values) = stored {
        for (name, v) in values {
            if k.contains_key(name) {
                k.insert(name.clone(), *v);
            }
        }
    }
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pipeline_produces_a_frame_with_a_structure_and_a_raster() {
        let f = run("a girl with long hair in a high ponytail, red bow", 160, 120, &serde_json::json!({}));
        assert!(f.rendered.painted.rgb.w == 160);
        assert!(f.rendered.painted.coverage > 0.0, "nothing was painted");
        assert!(f.plan.candidates > 3, "composition did not search");
        assert!(!f.rendered.structure.parts().is_empty());
        assert!(!f.intent.subjects.is_empty());
    }

    #[test]
    fn the_same_prompt_and_size_is_byte_identical() {
        let a = run("a girl with a red bow", 96, 96, &serde_json::json!({}));
        let b = run("a girl with a red bow", 96, 96, &serde_json::json!({}));
        assert_eq!(a.rendered.painted.rgb.data, b.rendered.painted.rgb.data);
        assert_eq!(a.rendered.structure, b.rendered.structure);
    }

    #[test]
    fn knowledge_seeds_only_known_knobs() {
        let base = default_knobs();
        let mut stored = BTreeMap::new();
        stored.insert("hair.length".to_string(), 1.4);
        stored.insert("not.a.knob".to_string(), 9.0);
        let seeded = seed_knobs(&base, Some(&stored));
        assert_eq!(seeded["hair.length"], 1.4);
        assert!(!seeded.contains_key("not.a.knob"));
        assert_eq!(seeded.len(), base.len());
    }
}
#[cfg(test)]
mod dump {
    use super::*;
    #[test]
    fn print_instances() {
        let intent = crate::prompt::interpret("the anime girl with long hair in a high ponytail, large red bow, city street at dusk");
        let graph = crate::visual_graph::build(&intent);
        let frame = crate::composition::layout::Frame::new(640, 480);
        let plan = crate::composition::plan(&graph, frame);
        let c = crate::synthesis::structure::construct(&intent, &graph, &plan);
        for i in c.structure.instances() {
            eprintln!("{:>4} {:<26} {:<10} T[{:>5.2} {:>5.2} {:>5.2} {:>5.2} {:>5.2} {:>5.2}] bbox {:?}", i.z, i.id, i.label, i.world.a, i.world.b, i.world.c, i.world.d, i.world.tx, i.world.ty, i.world_bbox().map(|b| ((b.x*100.0).round()/100.0, (b.y*100.0).round()/100.0, (b.w*100.0).round()/100.0, (b.h*100.0).round()/100.0)));
        }
        eprintln!("grammars {:?}", c.grammars);
        eprintln!("unplaced {:?}", intent.unplaced);
        let f = c.structure.field(190, 0.02);
        let loops = crate::synthesis::geometry::boundaries::marching_squares(&f, 0.0);
        for (i, l) in loops.iter().take(6).enumerate() {
            eprintln!("loop {i}: pts {} area {:.3} perim {:.3} bbox {:?}", l.pts.len(), l.area(), l.perimeter(), l.bounds());
        }
    }
}
