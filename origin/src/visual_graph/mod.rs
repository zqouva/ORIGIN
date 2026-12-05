//! Visual intent graph.
//!
//! The graph is the contract between *what the prompt meant* and *what the image
//! must contain*. It is not a scene, not a list of materials, and not a set of
//! drawing instructions. It is a hierarchy of entities with three things the
//! later stages cannot invent for themselves:
//!
//! * **containment** — a bow is a part of a ponytail, which is a part of hair,
//!   which is a part of a head. Move the head and everything below it moves.
//! * **depth** — the total order that decides what covers what.
//! * **constraints** — the properties the finished image must satisfy, each
//!   traceable to the clause that produced it.
//!
//! Everything here is serialisable, and `validation` can reject a graph without
//! an image ever being rendered, which is what makes this stage testable.

pub mod constraints;
pub mod entity;
pub mod relationship;
pub mod validation;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::geom::{Rect, Vec2};
use crate::prompt::{
    AttrKey, Category, Component as PromptComponent, Framing, SemanticIntent, Subject,
};

pub use constraints::{Constraint, ConstraintKind, Objective};
pub use entity::{Entity, Silhouette};
pub use relationship::{Link, Relationship};
pub use validation::{validate, Severity, Validation};

/// How many heads tall the figure reads, per framing. This is the number that
/// decides whether a portrait is a bust or a full figure, so it is derived from
/// the framing intent rather than chosen per prompt.
pub fn head_ratio(framing: Framing) -> f32 {
    match framing {
        Framing::CloseUp => 2.1,
        Framing::Portrait => 3.4,
        Framing::Cowboy => 4.6,
        Framing::FullBody => 7.2,
        Framing::ThreeQuarter => 6.0,
        Framing::Wide => 8.0,
        Framing::Unspecified => 6.4,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisualGraph {
    pub entities: Vec<Entity>,
    pub relationships: Vec<Relationship>,
    pub constraints: Vec<Constraint>,
    /// The entity the frame is organised around.
    pub focus: Option<String>,
    pub framing: Framing,
    pub notes: Vec<String>,
}

impl VisualGraph {
    pub fn get(&self, id: &str) -> Option<&Entity> {
        self.entities.iter().find(|e| e.id == id)
    }

    pub fn children(&self, id: &str) -> Vec<&Entity> {
        self.entities
            .iter()
            .filter(|e| e.parent.as_deref() == Some(id))
            .collect()
    }

    pub fn of_category(&self, category: Category) -> Vec<&Entity> {
        self.entities
            .iter()
            .filter(|e| e.category == category)
            .collect()
    }

    pub fn figures(&self) -> Vec<&Entity> {
        self.entities.iter().filter(|e| e.is_figure()).collect()
    }

    pub fn environment(&self) -> Option<&Entity> {
        self.entities
            .iter()
            .find(|e| e.category == Category::Environment)
    }
}

/// Build the graph from semantic intent.
///
/// Two things happen here that the prompt layer cannot do. First, entities the
/// grammar *implies* are added: every figure has a head and a torso even when the
/// prompt never says so, because a bow has to attach to something. Second, every
/// relation the prompt layer extracted becomes a graph link, and every property
/// with a numeric consequence becomes a constraint with a traceable origin.
pub fn build(intent: &SemanticIntent) -> VisualGraph {
    let framing = intent.composition.framing;
    let mut entities: Vec<Entity> = Vec::new();
    let mut relationships: Vec<Relationship> = Vec::new();
    let mut constraints: Vec<Constraint> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    // A figure is a body with implied anatomy; a prop is an object that stands on
    // its own. Only the first gets a head and a torso.
    let (figures, objects): (Vec<&Subject>, Vec<&Subject>) = intent
        .subjects
        .iter()
        .partition(|s| s.category.is_figure());

    // The environment is the backmost entity and always fills the frame.
    if let Some(env) = &intent.scene.environment {
        entities.push(Entity {
            id: env.id.clone(),
            label: env.noun.clone(),
            category: Category::Environment,
            parent: None,
            children: Vec::new(),
            attributes: flatten(&env.attributes),
            hint: Rect::new(0.0, 0.0, 1.0, 1.0),
            depth: 0,
            importance: env.importance,
            silhouette: Silhouette::Frame,
            implied: false,
        });
    }

    for subject in figures {
        let figure = figure_region(framing, subject.count, 0.5, 1.0, 1.0);
        entities.push(Entity {
            id: subject.id.clone(),
            label: subject.noun.clone(),
            category: subject.category,
            parent: None,
            children: Vec::new(),
            attributes: flatten(&subject.attributes),
            hint: figure,
            depth: 3,
            importance: subject.importance,
            silhouette: Silhouette::Mass,
            implied: false,
        });

        // Implied anatomy: the parts every figure has, in the order they stack.
        let head_id = format!("{}/head", subject.id);
        let head = head_region(figure, framing, 1.0);
        entities.push(Entity {
            id: head_id.clone(),
            label: "head".into(),
            // Body, not Character: implied anatomy must never be counted as a
            // second figure.
            category: Category::Body,
            parent: Some(subject.id.clone()),
            children: Vec::new(),
            attributes: BTreeMap::new(),
            hint: head,
            depth: 4,
            importance: 1.0,
            silhouette: Silhouette::Mass,
            implied: true,
        });
        let torso_id = format!("{}/torso", subject.id);
        let torso = torso_region(figure, head);
        entities.push(Entity {
            id: torso_id.clone(),
            label: "torso".into(),
            category: Category::Body,
            parent: Some(subject.id.clone()),
            children: Vec::new(),
            attributes: BTreeMap::new(),
            hint: torso,
            depth: 3,
            importance: 0.9,
            silhouette: Silhouette::Mass,
            implied: true,
        });
        relationships.push(rel(Link::Part, &head_id, &subject.id, 1.0, "implied anatomy"));
        relationships.push(rel(Link::Part, &torso_id, &subject.id, 1.0, "implied anatomy"));
        constraints.push(Constraint {
            id: format!("c/above/{head_id}"),
            kind: ConstraintKind::Above {
                upper: head_id.clone(),
                lower: torso_id.clone(),
                min_gap: 0.0,
            },
            weight: 1.0,
            origin: "implied anatomy".into(),
            objective: Objective::Structure,
        });
        constraints.push(Constraint {
            id: format!("c/within/{}", subject.id),
            kind: ConstraintKind::Within {
                entity: subject.id.clone(),
                region: Rect::new(0.03, 0.02, 0.94, 0.96),
            },
            weight: 0.8,
            origin: "frame margin".into(),
            objective: Objective::Composition,
        });
        constraints.push(Constraint {
            id: format!("c/ratio/{}", subject.id),
            kind: ConstraintKind::Ratio {
                a: head_id.clone(),
                b: subject.id.clone(),
                axis: crate::geom::Axis::Vertical,
                min: 0.85 / head_ratio(framing),
                max: 1.18 / head_ratio(framing),
            },
            weight: 0.7,
            origin: format!("head ratio for {:?}", framing),
            objective: Objective::Structure,
        });
        constraints.push(Constraint {
            id: format!("c/share/{}", subject.id),
            kind: ConstraintKind::SilhouetteShare {
                entity: subject.id.clone(),
                min: 0.16,
                max: 0.62,
            },
            weight: 0.6,
            origin: "subject must read at frame scale".into(),
            objective: Objective::Composition,
        });

        for component in &subject.components {
            add_component(
                &mut entities,
                &mut relationships,
                &mut constraints,
                subject,
                component,
                &head_id,
                &torso_id,
            );
        }

        // Depth order between the figure and its parts is implicit in `depth`,
        // but the covering relation has to be explicit for the raster stage.
        if entities.iter().any(|e| e.category == Category::Environment) {
            constraints.push(Constraint {
                id: format!("c/occludes/{}/env", subject.id),
                kind: ConstraintKind::Occludes {
                    front: subject.id.clone(),
                    back: "scene/environment".into(),
                },
                weight: 0.9,
                origin: "subject reads against the background".into(),
                objective: Objective::Composition,
            });
        }
    }

    // Standalone objects. No anatomy, no head, no ratio constraint: a mug is a
    // mug. It is placed in the subject band and must read at frame scale.
    for object in &objects {
        entities.push(Entity {
            id: object.id.clone(),
            label: object.noun.clone(),
            category: object.category,
            parent: None,
            children: Vec::new(),
            attributes: flatten(&object.attributes),
            hint: Rect::from_center(Vec2::new(0.5, 0.56), 0.34, 0.30),
            depth: 3,
            importance: object.importance,
            silhouette: Silhouette::Mass,
            implied: false,
        });
        constraints.push(Constraint {
            id: format!("c/within/{}", object.id),
            kind: ConstraintKind::Within {
                entity: object.id.clone(),
                region: Rect::new(0.03, 0.02, 0.94, 0.96),
            },
            weight: 0.8,
            origin: "frame margin".into(),
            objective: Objective::Composition,
        });
        constraints.push(Constraint {
            id: format!("c/share/{}", object.id),
            kind: ConstraintKind::SilhouetteShare {
                entity: object.id.clone(),
                min: 0.04,
                max: 0.40,
            },
            weight: 0.6,
            origin: "the object must read at frame scale".into(),
            objective: Objective::Composition,
        });
    }

    let figure_count = intent.subjects.iter().filter(|s| s.category.is_figure()).count();
    if figure_count > 1 {
        constraints.push(Constraint {
            id: "c/count/figures".into(),
            kind: ConstraintKind::Count {
                category: Category::Character,
                min: figure_count.min(255) as u8,
                max: figure_count.min(255) as u8,
            },
            weight: 0.9,
            origin: format!("{figure_count} figures in the prompt"),
            objective: Objective::Adherence,
        });
    }
    for s in &intent.subjects {
        if s.count > 1 {
            notes.push(format!(
                "count {} requested; instancing it as separate bodies lands with structure synthesis",
                s.count
            ));
        }
    }

    // Parent/child lists are derived, never authored, so they cannot disagree
    // with `parent`.
    for i in 0..entities.len() {
        if let Some(p) = entities[i].parent.clone() {
            if let Some(pi) = entities.iter().position(|e| e.id == p) {
                let id = entities[i].id.clone();
                entities[pi].children.push(id);
            }
        }
    }

    let focus = entities
        .iter()
        .find(|e| e.implied && e.label == "head")
        .or_else(|| entities.iter().find(|e| e.is_figure()))
        .or_else(|| entities.first())
        .map(|e| e.id.clone());

    if intent.unplaced.len() > 0 {
        notes.push(format!(
            "{} prompt word(s) not represented: {}",
            intent.unplaced.len(),
            intent.unplaced.join(", ")
        ));
    }
    notes.push(format!("prompt coverage {:.0}%", intent.coverage() * 100.0));

    let mut graph = VisualGraph {
        entities,
        relationships,
        constraints,
        focus,
        framing,
        notes,
    };
    // A graph that fails its own validation is reported, not silently returned.
    let check = validate(&graph);
    if !check.ok() {
        for f in check.findings.iter().filter(|f| f.severity == Severity::Error) {
            graph.notes.push(format!("invalid graph: {} — {}", f.code, f.detail));
        }
    }
    graph
}

fn add_component(
    entities: &mut Vec<Entity>,
    relationships: &mut Vec<Relationship>,
    constraints: &mut Vec<Constraint>,
    subject: &Subject,
    component: &PromptComponent,
    head_id: &str,
    torso_id: &str,
) {
    let parent_id = component.parent.clone();
    let parent_hint = entities
        .iter()
        .find(|e| e.id == parent_id)
        .map(|e| e.hint)
        .unwrap_or_else(|| entities[0].hint);

    // The grammar's proportions are expressed against the part an attachment
    // actually sits on, which is not always its structural parent: hair hangs on
    // the head, a garment on the torso, even though both are children of the
    // figure. Deriving hair from the whole figure makes its region taller than
    // the frame.
    let anchor = {
        let ancestor_is_figure = entities
            .iter()
            .find(|e| e.id == parent_id)
            .map(|e| e.is_figure())
            .unwrap_or(false);
        if ancestor_is_figure {
            let pick = |id: &str| entities.iter().find(|e| e.id == id).map(|e| e.hint);
            match component.category {
                Category::Hair | Category::Accessory => pick(head_id).unwrap_or(parent_hint),
                Category::Garment => pick(torso_id).unwrap_or(parent_hint),
                _ => parent_hint,
            }
        } else {
            parent_hint
        }
    };

    let (depth, silhouette, importance) = match component.category {
        Category::Hair => (2, Silhouette::Mass, component.importance),
        Category::Garment => (4, Silhouette::Mass, component.importance),
        Category::Accessory => (5, Silhouette::Mass, component.importance),
        Category::Effect => (6, Silhouette::Filament, component.importance),
        _ => (4, Silhouette::Mass, component.importance),
    };

    let hint = child_region(&component.noun, component.category, anchor);
    entities.push(Entity {
        id: component.id.clone(),
        label: component.noun.clone(),
        category: component.category,
        parent: Some(parent_id.clone()),
        children: Vec::new(),
        attributes: flatten(&component.attributes),
        hint,
        depth,
        importance,
        silhouette,
        implied: false,
    });

    relationships.push(rel(
        Link::RidesOn,
        &component.id,
        &parent_id,
        0.9,
        "part of a parent entity",
    ));

    // Only the hair mass that hangs on the figure contains the head. A ponytail
    // is hair too, but it rides on the hair and must not claim the skull.
    if component.category == Category::Hair && component.parent == subject.id {
        // Hair surrounds the head: the skull must be inside the hair region, and
        // the hair must not swallow the whole frame.
        constraints.push(Constraint {
            id: format!("c/contains/{}/head", component.id),
            kind: ConstraintKind::Contains {
                outer: component.id.clone(),
                inner: head_id.to_string(),
            },
            weight: 0.85,
            origin: "hair surrounds the head".into(),
            objective: Objective::Structure,
        });
    }

    if component.category != Category::Hair {
        constraints.push(Constraint {
            id: format!("c/occludes/{}", component.id),
            kind: ConstraintKind::Occludes {
                front: component.id.clone(),
                back: parent_id.clone(),
            },
            weight: 0.8,
            origin: "attachments sit in front of what they ride on".into(),
            objective: Objective::Structure,
        });
    }

    if component.category == Category::Garment && component.noun != "boots" {
        relationships.push(rel(
            Link::Wears,
            &component.id,
            &subject.id,
            0.9,
            "garment on the figure",
        ));
        if !torso_id.is_empty() {
            constraints.push(Constraint {
                id: format!("c/garment/{}/torso", component.id),
                kind: ConstraintKind::Contains {
                    outer: component.id.clone(),
                    inner: torso_id.to_string(),
                },
                weight: 0.5,
                origin: "clothing covers the torso".into(),
                objective: Objective::Structure,
            });
        }
    }

    if let Some(colour) = component.attributes.get(&AttrKey::Color) {
        if let Some(hue) = crate::prompt::tags::hue_of(&colour.value) {
            constraints.push(Constraint {
                id: format!("c/hue/{}", component.id),
                kind: ConstraintKind::Hue {
                    entity: component.id.clone(),
                    hue,
                    tolerance: 22.0,
                },
                weight: colour.weight.min(1.5),
                origin: format!("colour '{}' in the prompt", colour.value),
                objective: Objective::Style,
            });
        }
    }

    // A ponytail must read as a separate silhouette from the torso, or the
    // figure turns into a blob at small sizes. This is a real illustration
    // constraint, not a numerical nicety.
    if matches!(component.noun.as_str(), "ponytail" | "twintails" | "braid") {
        constraints.push(Constraint {
            id: format!("c/separated/{}", component.id),
            kind: ConstraintKind::Separated {
                a: component.id.clone(),
                b: torso_id.to_string(),
                min_gap: 0.01,
            },
            weight: 0.65,
            origin: "a long hair mass must read clear of the body".into(),
            objective: Objective::Composition,
        });
    }
}

fn flatten(attrs: &BTreeMap<AttrKey, crate::prompt::Attribute>) -> BTreeMap<String, String> {
    attrs
        .iter()
        .map(|(k, v)| (k.as_str().to_string(), v.value.clone()))
        .collect()
}

fn rel(link: Link, a: &str, b: &str, weight: f32, origin: &str) -> Relationship {
    Relationship {
        link,
        a: a.to_string(),
        b: b.to_string(),
        weight,
        origin: origin.to_string(),
    }
}

/// The region a child occupies inside its parent, in the parent's normalised
/// space. This is the whole of the provisional visual grammar: proportions
/// relative to the parent, no finished shapes.
///
/// It is a single function on purpose. The graph uses it to record a region of
/// influence; the composition planner uses it to place entities. Two
/// implementations would drift.
pub fn child_region(noun: &str, category: Category, parent: Rect) -> Rect {
    let rel = match (category, noun) {
        (Category::Hair, "hair") => Rect::new(-0.14, -0.46, 1.28, 1.46),
        (Category::Hair, "bangs") => Rect::new(-0.06, -0.34, 1.12, 0.58),
        (Category::Hair, "ponytail") => Rect::new(0.55, -0.30, 0.72, 1.10),
        (Category::Hair, "twintails") => Rect::new(-0.62, -0.42, 0.62, 1.10),
        (Category::Hair, "braid") => Rect::new(0.50, -0.30, 0.52, 1.45),
        (Category::Hair, "bun") => Rect::new(0.10, -0.52, 0.62, 0.48),
        (Category::Accessory, "bow") | (Category::Accessory, "ribbon") => {
            Rect::new(0.18, -0.38, 0.66, 0.42)
        }
        (Category::Accessory, "hat") | (Category::Accessory, "crown") => {
            Rect::new(-0.12, -0.46, 1.24, 0.46)
        }
        (Category::Accessory, "headband") => Rect::new(-0.08, -0.10, 1.16, 0.16),
        (Category::Accessory, "glasses") => Rect::new(0.02, 0.28, 0.96, 0.24),
        (Category::Accessory, "earring") => Rect::new(0.88, 0.44, 0.26, 0.20),
        (Category::Accessory, "necklace") => Rect::new(0.28, 0.02, 0.44, 0.16),
        (Category::Garment, _) => Rect::new(0.02, -0.06, 0.96, 0.94),
        (Category::Effect, _) => Rect::new(-0.20, -0.20, 1.40, 1.40),
        (Category::Prop, _) => Rect::new(0.62, 0.34, 0.30, 0.30),
        _ => Rect::new(0.12, 0.06, 0.76, 0.82),
    };
    parent.sub(rel)
}

/// Where a figure sits for a given anchor and scale.
///
/// Width is derived from height through an aspect correction: a figure is about
/// 0.44 as wide as it is tall *in pixels*, and normalised coordinates are not
/// pixels. Both the graph hint and the planner call this, so the system has one
/// definition of a figure's proportions.
pub fn figure_region(framing: Framing, count: u8, cx: f32, scale: f32, aspect: f32) -> Rect {
    let h = framing.figure_height() * scale * if count > 1 { 0.82 } else { 1.0 };
    let w = h * 0.44 / aspect.max(0.2);
    Rect::new(cx - w * 0.5, framing.head_at(), w, h)
}

/// The head, at the top of the figure, one `head_ratio`-th of its height.
pub fn head_region(figure: Rect, framing: Framing, aspect: f32) -> Rect {
    let h = (figure.h / head_ratio(framing)).max(0.02);
    let w = h * 0.78 / aspect.max(0.2);
    Rect::new(figure.center().x - w * 0.5, figure.y, w, h)
}

/// The torso runs from just under the chin to the bottom of the figure.
pub fn torso_region(figure: Rect, head: Rect) -> Rect {
    let top = head.y + head.h * 0.94;
    Rect::new(
        figure.center().x - figure.w * 0.46,
        top,
        figure.w * 0.92,
        (figure.bottom() - top).max(0.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt;

    fn anime_girl() -> VisualGraph {
        build(&prompt::interpret(
            "brown-skinned anime girl, long hair in a high ponytail, large red bow, \
             city street at dusk, dynamic pose",
        ))
    }

    #[test]
    fn a_figure_always_has_an_implied_head_and_torso() {
        let g = anime_girl();
        assert!(g.get("char-1/head").is_some());
        assert!(g.get("char-1/torso").is_some());
        assert!(g.get("char-1/head").unwrap().implied);
    }

    #[test]
    fn the_part_hierarchy_survives_into_the_graph() {
        let g = anime_girl();
        let ponytail = g.get("char-1/ponytail").unwrap();
        let hair = g.get("char-1/hair").unwrap();
        let bow = g.get("char-1/bow").unwrap();
        assert_eq!(ponytail.parent.as_deref(), Some(hair.id.as_str()));
        assert_eq!(bow.parent.as_deref(), Some(ponytail.id.as_str()));
        assert!(hair.children.contains(&ponytail.id));
    }

    #[test]
    fn depth_orders_hair_behind_the_figure_and_accessories_in_front() {
        let g = anime_girl();
        assert!(g.get("char-1/hair").unwrap().depth < g.get("char-1").unwrap().depth);
        assert!(g.get("char-1/bow").unwrap().depth > g.get("char-1/hair").unwrap().depth);
        assert!(g.environment().unwrap().depth < g.figures()[0].depth);
    }

    #[test]
    fn constraints_are_derived_with_their_origin() {
        let g = anime_girl();
        let hue = g
            .constraints
            .iter()
            .find(|c| matches!(c.kind, ConstraintKind::Hue { .. }))
            .expect("the red bow yields a hue constraint");
        assert!(hue.origin.contains("red"));
        let sep = g
            .constraints
            .iter()
            .find(|c| matches!(c.kind, ConstraintKind::Separated { .. }))
            .expect("a ponytail must read clear of the torso");
        assert_eq!(sep.objective, Objective::Composition);
    }

    #[test]
    fn the_graph_validates() {
        let g = anime_girl();
        let v = validate(&g);
        assert!(v.ok(), "errors: {:?}", v.findings);
    }

    #[test]
    fn the_hair_region_is_sized_on_the_head_not_the_whole_figure() {
        let g = anime_girl();
        let hair = g.get("char-1/hair").unwrap();
        let head = g.get("char-1/head").unwrap();
        assert!(
            hair.hint.area() < head.hint.area() * 6.0,
            "hair region {:?} is not proportional to the head {:?}",
            hair.hint,
            head.hint
        );
    }

    #[test]
    fn only_the_hair_mass_claims_the_skull() {
        let g = anime_girl();
        let n = g
            .constraints
            .iter()
            .filter(|c| matches!(c.kind, ConstraintKind::Contains { .. }))
            .filter(|c| c.origin.contains("hair surrounds"))
            .count();
        assert_eq!(n, 1, "ponytail must not also contain the head");
    }

    #[test]
    fn focus_lands_on_the_head() {
        let g = anime_girl();
        assert_eq!(g.focus.as_deref(), Some("char-1/head"));
    }

    #[test]
    fn a_still_life_gets_no_anatomy() {
        let g = build(&prompt::interpret("a ceramic mug on a wooden desk"));
        assert!(g.figures().is_empty());
        assert!(g.get("char-1/head").is_none());
        assert!(g.get("char-1/torso").is_none());
        let labels: Vec<&str> = g.entities.iter().map(|e| e.label.as_str()).collect();
        assert!(labels.contains(&"mug") && labels.contains(&"desk"), "{labels:?}");
        assert!(validate(&g).ok());
    }

    #[test]
    fn an_environment_only_prompt_still_builds() {
        let g = build(&prompt::interpret("a quiet city street at dusk"));
        assert!(g.figures().is_empty());
        assert_eq!(g.environment().unwrap().label, "street");
        assert!(validate(&g).ok());
    }
}
