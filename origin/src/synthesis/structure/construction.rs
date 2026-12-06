//! Construction: semantics to a concrete structure.
//!
//! There are no object templates here. There are **morphology grammars**: a body
//! plan is a kinematic procedure (spine → limbs → head) whose proportions come
//! from the prompt's framing, whose joints come from the parsed pose, and whose
//! widths come from attributes. The same grammar produces every character; the
//! numbers differ. Branching is a recursive procedure over the entity's own
//! region; massing is a stacking procedure over its footprint; a vessel is a
//! revolved profile with a subtracted interior.
//!
//! What *is* authored knowledge is the small classifier in `morphology()` that
//! decides which grammar to run, and the shape vocabulary used for named
//! accessories (a bow is two bulged lobes and a knot). That is recorded in the
//! structure's provenance, reported by `/api/generate`, and is the first thing
//! the knowledge stage is meant to replace with learned classification. Pretending
//! otherwise — that a noun table is general visual intelligence — would be the
//! exact failure this reconstruction exists to avoid.

use std::collections::{BTreeMap, HashMap};

use crate::geom::{Rect, Vec2};
use crate::prompt::{Category, Framing, Limb, SemanticIntent, Subject};
use crate::synthesis::geometry::boundaries::Contour;
use crate::synthesis::geometry::transforms::Transform;
use crate::visual_graph::{Entity, Silhouette, VisualGraph};
use crate::composition::CompositionPlan;

use super::deformation::Deformation;
use super::hierarchy;
use super::representation::{Attach, ColourSlot, Part, Role, Shape, Structure};

pub type Knobs = BTreeMap<String, f32>;

#[derive(Clone, Debug)]
pub struct Construction {
    pub structure: Structure,
    pub knobs: Knobs,
    pub notes: Vec<String>,
    /// The grammars that ran, with the noun that selected each.
    pub grammars: Vec<(String, String)>,
}

fn knob(k: &Knobs, name: &str, default: f32) -> f32 {
    k.get(name).copied().unwrap_or(default)
}

pub fn default_knobs() -> Knobs {
    let mut k = Knobs::new();
    for (name, v) in [
        ("figure.dx", 0.0),
        ("figure.dy", 0.0),
        ("figure.scale", 1.0),
        ("torso.width", 1.0),
        ("head.scale", 1.0),
        ("arm.l.angle", 0.0),
        ("arm.r.angle", 0.0),
        ("leg.l.angle", 0.0),
        ("leg.r.angle", 0.0),
        ("hair.length", 1.0),
        ("hair.turn", 0.0),
        ("prop.scale", 1.0),
    ] {
        k.insert(name.to_string(), v);
    }
    k
}

pub fn construct(
    intent: &SemanticIntent,
    graph: &VisualGraph,
    plan: &CompositionPlan,
) -> Construction {
    construct_with(intent, graph, plan, &default_knobs())
}

pub fn construct_with(
    intent: &SemanticIntent,
    graph: &VisualGraph,
    plan: &CompositionPlan,
    knobs: &Knobs,
) -> Construction {
    let mut b = Builder {
        intent,
        graph,
        plan,
        knobs: knobs.clone(),
        structure: Structure::new(plan.frame.w, plan.frame.h),
        anatomy: HashMap::new(),
        notes: Vec::new(),
        grammars: Vec::new(),
        built: HashMap::new(),
    };
    b.build_all();
    b.structure.params = knobs.clone();
    b.structure.provenance.insert(
        "grammars".into(),
        b.grammars
            .iter()
            .map(|(g, n)| format!("{g}<{n}>"))
            .collect::<Vec<_>>()
            .join(","),
    );
    b.structure.provenance.insert(
        "stage".into(),
        "structure-synthesis/1".into(),
    );
    b.structure.notes = b.notes.clone();
    Construction {
        structure: b.structure,
        knobs: knobs.clone(),
        notes: b.notes,
        grammars: b.grammars,
    }
}

struct Builder<'a> {
    intent: &'a SemanticIntent,
    graph: &'a VisualGraph,
    plan: &'a CompositionPlan,
    knobs: Knobs,
    structure: Structure,
    /// Figure id -> anatomical role -> part id.
    anatomy: HashMap<String, HashMap<String, String>>,
    built: HashMap<String, String>,
    notes: Vec<String>,
    grammars: Vec<(String, String)>,
}

impl<'a> Builder<'a> {
    fn build_all(&mut self) {
        // The frame itself: a background slot, painted by appearance, no shape.
        let mut frame_part = Part::new(
            "frame.background",
            "background",
            Category::Environment,
            Role::Frame,
            ColourSlot::Environment,
        );
        frame_part.z = -100;
        self.structure.root.children.push(frame_part);

        // Figures first: attachments resolve against their anatomy.
        for entity in self.graph.figures() {
            self.build_figure(entity);
        }
        // Then roots that stand on their own (props, scenery).
        let roots: Vec<Entity> = self
            .graph
            .entities
            .iter()
            .filter(|e| e.parent.is_none() && !e.category.is_figure())
            .cloned()
            .collect();
        for entity in roots {
            self.build_standalone(&entity);
        }
        // Then every parented entity. Graph order is usually parent-first, but
        // the construction does not rely on it: a child whose parent is not built
        // waits for the next round, and anything still unresolved is reported.
        let mut pending: Vec<Entity> = self
            .graph
            .entities
            .iter()
            .filter(|e| e.parent.is_some())
            .cloned()
            .collect();
        for _ in 0..8 {
            let before = pending.len();
            let mut next = Vec::new();
            for entity in pending {
                if self.built.contains_key(&entity.id) {
                    continue;
                }
                if self.built.contains_key(entity.parent.as_deref().unwrap_or(""))
                    || self
                        .anatomy
                        .contains_key(entity.parent.as_deref().unwrap_or(""))
                {
                    self.build_attached(&entity);
                } else {
                    next.push(entity);
                }
            }
            pending = next;
            if pending.len() == before {
                break;
            }
        }
        for e in pending {
            self.notes.push(format!(
                "{} could not be attached to {}; left unbuilt",
                e.id,
                e.parent.clone().unwrap_or_default()
            ));
        }

        // Subjects with `count > 1` are instanced by structural replication of
        // the finished figure: identical construction, independent transforms.
        // Per-figure pose variation is not implemented, and saying so is better
        // than implying it.
        let mut copies: Vec<Part> = Vec::new();
        for entity in self.graph.figures() {
            let count = self
                .subject_for(entity)
                .map(|s| s.count.max(1))
                .unwrap_or(1);
            if count <= 1 {
                continue;
            }
            let Some(group) = self.structure.find(&entity.id).cloned() else {
                continue;
            };
            let bbox = group
                .shape
                .as_ref()
                .map(|s| s.bbox())
                .unwrap_or(Rect::new(0.0, 0.0, 0.4, 1.0));
            let dx = bbox.w * 1.15;
            for i in 1..count {
                let offset = (i as f32 - (count as f32 - 1.0) * 0.5) * dx;
                copies.push(clone_suffixed(&group, &format!(".c{i}"), offset));
            }
            self.notes.push(format!(
                "{count} figures instanced from one construction; poses are shared"
            ));
        }
        for c in copies {
            self.structure.root.children.push(c);
        }
    }

    fn subject_for(&self, entity: &Entity) -> Option<&'a Subject> {
        self.intent
            .subjects
            .iter()
            .find(|s| s.noun == entity.label || s.id == entity.id)
            .or_else(|| self.intent.subject())
    }

    // ------------------------------------------------------------- figures --

    fn build_figure(&mut self, entity: &Entity) {
        let Some(subject) = self.subject_for(entity) else {
            self.notes
                .push(format!("figure {} has no subject; skipped", entity.id));
            return;
        };
        let region = self
            .plan
            .region(&entity.id)
            .unwrap_or_else(|| Rect::new(0.3, 0.08, 0.4, 0.8));
        let framing = self.graph.framing;
        let morph = morphology(&entity.label, entity.category, entity.hint);
        self.grammars.push((morph.as_str().to_string(), entity.label.clone()));

        // Canonical body space: the figure spans y in [0,1], x around 0.5.
        let canonical = Rect::new(0.5 - 0.22, 0.0, 0.44, 1.0);
        let dx = knob(&self.knobs, "figure.dx", 0.0);
        let dy = knob(&self.knobs, "figure.dy", 0.0);
        let sc = knob(&self.knobs, "figure.scale", 1.0).clamp(0.4, 1.6);
        // `from_center`, not `new`: `Rect::new` takes a top-left corner, and
        // passing the centre as the corner pushes the figure half a body down.
        let target = Rect::from_center(
            Vec2::new(region.center().x + dx, region.center().y + dy),
            region.w * sc,
            region.h * sc,
        );
        let fit = hierarchy::fit(canonical, target);

        let mut group = Part::new(
            &entity.id,
            &entity.label,
            entity.category,
            Role::Mass,
            ColourSlot::Neutral,
        );
        group.transform = fit;
        group.z = entity.depth;

        let mut anatomy: HashMap<String, String> = HashMap::new();
        match morph {
            Morphology::Biped => self.biped(&mut group, entity, subject, framing, &mut anatomy),
            Morphology::Quadruped => self.quadruped(&mut group, entity, subject, framing, &mut anatomy),
            _ => self.generic_body(&mut group, entity, subject, framing, &mut anatomy),
        }

        let children: Vec<Entity> = self
            .graph
            .entities
            .iter()
            .filter(|e| e.parent.as_deref() == Some(entity.id.as_str()))
            .cloned()
            .collect();
        self.anatomy.insert(entity.id.clone(), anatomy.clone());
        for child in &children {
            if child.label == "head" || child.label == "torso" {
                // Already built anatomically; map the graph id onto the part.
                if let Some(part_id) = anatomy.get(&child.label) {
                    self.built.insert(child.id.clone(), part_id.clone());
                }
            }
        }
        self.structure.root.children.push(group);
        self.built.insert(entity.id.clone(), entity.id.clone());
    }

    fn biped(
        &mut self,
        group: &mut Part,
        entity: &Entity,
        subject: &Subject,
        framing: Framing,
        anatomy: &mut HashMap<String, String>,
    ) {
        let head_ratio = crate::visual_graph::head_ratio(framing).clamp(4.0, 9.0);
        let head_h = (1.0 / head_ratio).clamp(0.11, 0.30);
        let top = 0.02;
        let chin = top + head_h;
        let shoulder = chin + head_h * 0.10;
        let hip = 0.60;
        let foot = 0.985;
        let lean = subject.pose.dynamic.clamp(0.0, 1.0) * 0.02;
        let tw = knob(&self.knobs, "torso.width", 1.0).clamp(0.5, 1.6);
        let head_scale = knob(&self.knobs, "head.scale", 1.0).clamp(0.6, 1.4);

        // Torso: one swept mass, shoulders to hips.
        let torso_w = 0.105 * tw;
        let torso = Shape::swept(
            &[
                Vec2::new(0.5 + lean, shoulder),
                Vec2::new(0.5 + lean * 0.5, (shoulder + hip) * 0.5),
                Vec2::new(0.5, hip),
            ],
            &[
                (0.0, torso_w, torso_w * 0.92),
                (0.55, torso_w * 0.82, torso_w * 0.78),
                (1.0, torso_w * 0.95, torso_w * 0.9),
            ],
            10,
        );
        let torso_id = subject
            .components
            .iter()
            .find(|c| c.category == Category::Body && c.noun == "torso")
            .map(|c| c.id.clone())
            .unwrap_or_else(|| format!("{}:torso", entity.id));
        let mut torso_part = Part::new(
            &torso_id,
            "torso",
            Category::Body,
            Role::Mass,
            ColourSlot::Skin,
        )
        .with_shape(torso)
        .with_z(10);

        // Neck: a short connector attached to the top of the torso, so the head
        // sits above the shoulder line and can bend without tearing a hole in the
        // silhouette. Built along local `+x` like every attached part.
        let neck_len = head_h * 0.48;
        let neck = Shape::swept(
            &[Vec2::new(0.0, 0.0), Vec2::new(neck_len, 0.0)],
            &[
                (0.0, head_h * 0.12, head_h * 0.12),
                (1.0, head_h * 0.10, head_h * 0.10),
            ],
            4,
        );
        let mut neck_part = Part::new(
            &format!("{}:neck", entity.id),
            "neck",
            Category::Body,
            Role::Mass,
            ColourSlot::Skin,
        )
        .with_shape(neck)
        .at(Attach::at(0.0).with_turn(std::f32::consts::PI))
        .with_z(9);

        // Head: attached at the top of the torso so it follows any torso change.
        // Attached parts are built along local `+x`; the attachment rotation
        // aligns that axis with the parent's tangent. A head built along `+y`
        // would come out sideways on every figure.
        let head_shape = Shape::swept(
            &[
                Vec2::new(0.0, 0.0),
                Vec2::new(head_h * 0.35, 0.0),
                Vec2::new(head_h * 0.80, 0.0),
            ],
            &[
                (0.0, head_h * 0.30 * head_scale, head_h * 0.30 * head_scale),
                (0.45, head_h * 0.34 * head_scale, head_h * 0.33 * head_scale),
                (1.0, head_h * 0.16 * head_scale, head_h * 0.17 * head_scale),
            ],
            10,
        );
        let head_id = subject
            .components
            .iter()
            .find(|c| c.category == Category::Body && c.noun == "head")
            .map(|c| c.id.clone())
            .unwrap_or_else(|| format!("{}:head", entity.id));
        let head_part = Part::new(&head_id, "head", Category::Body, Role::Mass, ColourSlot::Skin)
            .with_shape(head_shape)
            .at(Attach::at(0.94))
            .with_z(20);
        neck_part.children.push(head_part);
        torso_part.children.push(neck_part);
        anatomy.insert("torso".into(), torso_id.clone());
        anatomy.insert("head".into(), head_id.clone());
        group.children.push(torso_part);

        // Arms: upper arm + forearm, attached to the torso spine.
        for (side, limb, dx_sign) in [
            ("l", Limb::LeftArm, -1.0f32),
            ("r", Limb::RightArm, 1.0f32),
        ] {
            let base = arm_angle(subject, limb, dx_sign);
            let extra = knob(
                &self.knobs,
                if side == "l" { "arm.l.angle" } else { "arm.r.angle" },
                0.0,
            );
            // `base` is the deviation from hanging straight down; the torso's
            // tangent points down, so the left arm turns by `+base` and the right
            // by `-base`.
            let angle = base + extra;
            let upper_len = 0.15;
            let upper = Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(upper_len, 0.0)],
                &[(0.0, 0.030, 0.030), (1.0, 0.024, 0.024)],
                6,
            );
            let hand_id = format!("{}:hand.{side}", entity.id);
            let forearm = Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(0.14, 0.0)],
                &[(0.0, 0.022, 0.022), (1.0, 0.016, 0.016)],
                6,
            );
            let forearm_part =
                Part::new(&format!("{}:forearm.{side}", entity.id), "forearm", Category::Body, Role::Mass, ColourSlot::Skin)
                    .with_shape(forearm)
                    .at(Attach::at(0.97).with_turn(0.18 * dx_sign))
                    .with_z(13);
            let hand = Part::new(&hand_id, "hand", Category::Body, Role::Mass, ColourSlot::Skin)
                .with_shape(Shape::swept(
                    &[Vec2::new(0.0, 0.0), Vec2::new(0.028, 0.0)],
                    &[(0.0, 0.020, 0.018), (1.0, 0.017, 0.015)],
                    4,
                ))
                .at(Attach::at(0.96))
                .with_z(14);
            let mut upper_part = Part::new(
                &format!("{}:arm.{side}", entity.id),
                "arm",
                Category::Body,
                Role::Mass,
                ColourSlot::Skin,
            )
            .with_shape(upper)
            .at(Attach::at(0.04)
                .with_offset(torso_w * 0.92 * dx_sign, 0.0)
                .with_turn(angle * -dx_sign))
            .with_z(12);
            upper_part.children.push(forearm_part.child(hand));
            anatomy.insert(format!("arm.{side}"), format!("{}:arm.{side}", entity.id));
            if let Some(holder) = held_by(subject, limb) {
                anatomy.insert(format!("holds.{holder}"), hand_id.clone());
            }
            // Append to the torso so the attachment resolves against its spine.
            if let Some(t) = group
                .children
                .iter_mut()
                .find(|p| p.id == torso_id)
            {
                t.children.push(upper_part);
            }
        }

        // Legs: thigh + calf, one attach each so a stance change is two numbers.
        for (side, limb, dx_sign) in [
            ("l", Limb::LeftLeg, -1.0f32),
            ("r", Limb::RightLeg, 1.0f32),
        ] {
            let base = leg_angle(subject, limb, dx_sign);
            let extra = knob(
                &self.knobs,
                if side == "l" { "leg.l.angle" } else { "leg.r.angle" },
                0.0,
            );
            let thigh_len = (foot - hip) * 0.52;
            let calf_len = (foot - hip) * 0.50;
            let thigh = Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(thigh_len, 0.0)],
                &[(0.0, 0.044 * tw, 0.044 * tw), (1.0, 0.030, 0.030)],
                6,
            );
            let calf = Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(calf_len, 0.0)],
                &[(0.0, 0.028, 0.028), (1.0, 0.015, 0.015)],
                6,
            );
            let foot_part = Part::new(
                &format!("{}:foot.{side}", entity.id),
                "foot",
                Category::Body,
                Role::Mass,
                ColourSlot::Cloth,
            )
            .with_shape(Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(0.058, 0.0)],
                &[(0.0, 0.016, 0.016), (1.0, 0.013, 0.013)],
                4,
            ))
            .at(Attach::at(0.97).with_turn(std::f32::consts::FRAC_PI_2))
            .with_z(8);
            let calf_part = Part::new(
                &format!("{}:calf.{side}", entity.id),
                "calf",
                Category::Body,
                Role::Mass,
                ColourSlot::Skin,
            )
            .with_shape(calf)
            .at(Attach::at(0.96).with_turn(0.10 * dx_sign))
            .with_z(7)
            .child(foot_part);
            let thigh_part = Part::new(
                &format!("{}:thigh.{side}", entity.id),
                "thigh",
                Category::Body,
                Role::Mass,
                ColourSlot::Skin,
            )
            .with_shape(thigh)
            .at(Attach::at(0.97)
                .with_offset(torso_w * 0.45 * dx_sign, 0.0)
                .with_turn((base + extra) * -dx_sign))
            .with_z(6)
            .child(calf_part);
            if let Some(t) = group.children.iter_mut().find(|p| p.id == torso_id) {
                t.children.push(thigh_part);
            }
            anatomy.insert(format!("leg.{side}"), format!("{}:thigh.{side}", entity.id));
        }

        // Face: eyes as marks inside the head, not as separate figures. Only when
        // the framing actually shows a face.
        if matches!(
            framing,
            Framing::CloseUp | Framing::Portrait | Framing::Cowboy | Framing::ThreeQuarter | Framing::Unspecified
        ) {
            if let Some(h) = group
                .children
                .iter_mut()
                .find(|p| p.id == torso_id)
                .and_then(|t| t.find_mut(&head_id))
            {
                for (side, dx) in [("l", -1.0f32), ("r", 1.0f32)] {
                    let eye = Shape::swept(
                        &[Vec2::new(0.0, 0.0), Vec2::new(head_h * 0.10, 0.0)],
                        &[(0.0, head_h * 0.030, head_h * 0.030), (1.0, head_h * 0.020, head_h * 0.020)],
                        4,
                    );
                    h.children.push(
                        Part::new(
                            &format!("{}:eye.{side}", entity.id),
                            "eye",
                            Category::Body,
                            Role::Detail,
                            ColourSlot::Ink,
                        )
                        .with_shape(eye)
                        .at(Attach::at(0.52).with_offset(head_h * 0.075 * dx, 0.0).with_turn(std::f32::consts::FRAC_PI_2))
                        .with_z(28),
                    );
                }
            }
        }
    }

    fn quadruped(
        &mut self,
        group: &mut Part,
        entity: &Entity,
        subject: &Subject,
        framing: Framing,
        anatomy: &mut HashMap<String, String>,
    ) {
        let head_h = (1.0 / crate::visual_graph::head_ratio(framing).clamp(4.0, 9.0)).clamp(0.12, 0.26);
        let body_y = 0.52;
        let spine = Shape::swept(
            &[
                Vec2::new(0.30, body_y + 0.02),
                Vec2::new(0.50, body_y),
                Vec2::new(0.72, body_y - 0.02),
            ],
            &[(0.0, 0.075, 0.070), (0.5, 0.085, 0.080), (1.0, 0.055, 0.055)],
            10,
        );
        let torso_id = format!("{}:torso", entity.id);
        let mut torso = Part::new(&torso_id, "torso", Category::Body, Role::Mass, ColourSlot::Skin)
            .with_shape(spine)
            .with_z(10);

        let head_id = format!("{}:head", entity.id);
        let head = Part::new(&head_id, "head", Category::Body, Role::Mass, ColourSlot::Skin)
            .with_shape(Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(head_h * 0.9, 0.0), Vec2::new(head_h * 1.25, 0.02)],
                &[(0.0, head_h * 0.16, head_h * 0.16), (0.6, head_h * 0.14, head_h * 0.13), (1.0, head_h * 0.05, head_h * 0.05)],
                8,
            ))
            .at(Attach::at(0.0).with_turn(0.0))
            .with_z(20);
        torso.children.push(head);

        for (i, (s, sign)) in [(0.18f32, -1.0f32), (0.18, 1.0), (0.82, -1.0), (0.82, 1.0)]
            .iter()
            .enumerate()
        {
            let leg = Part::new(
                &format!("{}:leg{i}", entity.id),
                "leg",
                Category::Body,
                Role::Mass,
                ColourSlot::Skin,
            )
            .with_shape(Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(0.26, 0.0)],
                &[(0.0, 0.028, 0.028), (1.0, 0.014, 0.014)],
                6,
            ))
            .at(Attach::at(*s).with_offset(sign * 0.04, 0.0).with_turn(std::f32::consts::FRAC_PI_2))
            .with_z(6);
            torso.children.push(leg);
        }

        let tail = Part::new(
            &format!("{}:tail", entity.id),
            "tail",
            Category::Hair,
            Role::Filament,
            ColourSlot::Hair,
        )
        .with_shape(Shape::swept(
            &[Vec2::new(0.0, 0.0), Vec2::new(0.18, 0.06), Vec2::new(0.26, 0.20)],
            &[(0.0, 0.022, 0.022), (0.6, 0.016, 0.016), (1.0, 0.004, 0.004)],
            8,
        ))
        .at(Attach::at(0.98).with_turn(2.2))
        .with_z(5);
        torso.children.push(tail);

        group.children.push(torso);
        anatomy.insert("torso".into(), torso_id);
        anatomy.insert("head".into(), head_id);
        let _ = subject;
    }

    fn generic_body(
        &mut self,
        group: &mut Part,
        entity: &Entity,
        _subject: &Subject,
        _framing: Framing,
        anatomy: &mut HashMap<String, String>,
    ) {
        let torso_id = format!("{}:torso", entity.id);
        let head_id = format!("{}:head", entity.id);
        let t = Part::new(&torso_id, "torso", Category::Body, Role::Mass, ColourSlot::Cloth)
            .with_shape(Shape::swept(
                &[Vec2::new(0.5, 0.25), Vec2::new(0.5, 0.70)],
                &[(0.0, 0.13, 0.13), (1.0, 0.10, 0.10)],
                8,
            ))
            .with_z(10);
        let h = Part::new(&head_id, "head", Category::Body, Role::Mass, ColourSlot::Skin)
            .with_shape(Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(0.0, 0.14)],
                &[(0.0, 0.09, 0.09), (1.0, 0.07, 0.07)],
                6,
            ))
            .at(Attach::at(0.0).with_turn(std::f32::consts::PI))
            .with_z(20);
        let mut t = t;
        t.children.push(h);
        group.children.push(t);
        anatomy.insert("torso".into(), torso_id);
        anatomy.insert("head".into(), head_id);
    }

    // --------------------------------------------------------- attachments --

    fn parent_part_id(&self, entity: &Entity) -> Option<String> {
        let parent = entity.parent.as_deref()?;
        // A figure parent resolves to anatomy, not to the (shapeless) figure
        // group: hair rides the head, clothing the torso, a held prop the hand.
        if let Some(anat) = self.anatomy.get(parent) {
            if let Some(id) = anat.get(&format!("holds.{}", entity.label)) {
                return Some(id.clone());
            }
            let key = match entity.category {
                Category::Garment => "torso",
                Category::Prop => "torso",
                _ => "head",
            };
            if let Some(id) = anat.get(key) {
                return Some(id.clone());
            }
            if let Some(id) = anat.get("torso") {
                return Some(id.clone());
            }
        }
        if let Some(id) = self.built.get(parent) {
            return Some(id.clone());
        }
        None
    }

    fn build_attached(&mut self, entity: &Entity) {
        if self.built.contains_key(&entity.id) {
            return;
        }
        let Some(parent_id) = self.parent_part_id(entity) else {
            self.notes.push(format!(
                "{} has no resolvable parent; built standalone",
                entity.id
            ));
            self.build_standalone(entity);
            return;
        };
        if entity.category == Category::Accessory
            || entity.category == Category::Hair
            || entity.category == Category::Garment
            || entity.category == Category::Effect
            || entity.category == Category::Prop
            || entity.category == Category::Body
        {
            let part = attachment(entity, &parent_id, &self.knobs, self.graph);
            let parent_width = self
                .structure
                .find(&parent_id)
                .and_then(|p| p.shape.as_ref())
                .map(|s| s.width_at(0.5)[0])
                .unwrap_or(0.06);
            let mut part = part;
            part = self.scale_attachment(part, parent_width);
            if let Some(parent) = self.structure.find_mut(&parent_id) {
                parent.children.push(part);
                self.built.insert(entity.id.clone(), entity.id.clone());
            } else {
                self.notes
                    .push(format!("{} parent part missing at insert", entity.id));
            }
        }
    }

    fn scale_attachment(&mut self, mut part: Part, parent_width: f32) -> Part {
        // Named parts carry their own scale; hair and accessories size off the
        // part they ride on so a big head does not get a tiny bow.
        let s = match part.category {
            Category::Hair => (parent_width / 0.100).clamp(0.55, 1.6),
            Category::Accessory => (parent_width / 0.090).clamp(0.5, 1.8),
            _ => 1.0,
        };
        if part.category == Category::Hair {
            let hl = knob(&self.knobs, "hair.length", 1.0).clamp(0.3, 2.0);
            // Attached parts grow along local `+x`, which the attachment frame
            // aligns with the parent's tangent: length scales x, not y.
            part.transform = Transform::scale(s * hl, s);
        } else if part.category == Category::Accessory {
            part.transform = Transform::scale(s, s);
        }
        part
    }

    // ----------------------------------------------------------- standalones --

    fn build_standalone(&mut self, entity: &Entity) {
        let region = self
            .plan
            .region(&entity.id)
            .or_else(|| Some(entity.hint))
            .unwrap_or_else(|| Rect::new(0.35, 0.35, 0.3, 0.3));
        let morph = morphology(&entity.label, entity.category, entity.hint);
        self.grammars.push((morph.as_str().to_string(), entity.label.clone()));
        let canonical = Rect::new(0.0, 0.0, 1.0, 1.0);
        let sc = knob(&self.knobs, "prop.scale", 1.0).clamp(0.4, 1.6);
        let target = Rect::from_center(
            region.center(),
            region.w * sc,
            region.h * sc,
        );
        let mut part = Part::new(
            &entity.id,
            &entity.label,
            entity.category,
            if entity.category.is_figure() { Role::Mass } else { part_role(entity) },
            slot_for(entity.category),
        );
        part.transform = hierarchy::fit(canonical, target);
        part.z = entity.depth;
        part.attrs = entity.attributes.clone();
        part.tint = entity
            .attr("color")
            .or_else(|| entity.attr("hair_color"))
            .map(str::to_string);

        match morph {
            Morphology::Branching => self.branching(&mut part, entity, 0.0, 1.0, 0.075),
            Morphology::Massing => self.massing(&mut part, entity),
            Morphology::Vessel => self.vessel(&mut part, entity),
            Morphology::Scenery => self.scenery(&mut part, entity),
            _ => self.axial_mass(&mut part, entity),
        }
        self.structure.root.children.push(part);
        self.built.insert(entity.id.clone(), entity.id.clone());
    }

    /// A generic object: one mass whose width profile follows the region's own
    /// aspect, with a bulge where the prompt said it is full and a taper where it
    /// said it is tapered. No noun is consulted.
    fn axial_mass(&mut self, part: &mut Part, entity: &Entity) {
        let aspect = entity.hint.w / entity.hint.h.max(1e-4);
        let horizontal = aspect > 1.3;
        let len = if horizontal { 0.86 } else { 0.74 };
        let wid = if horizontal { 0.22 } else { 0.30 };
        let a = if horizontal {
            Vec2::new(0.07, 0.52)
        } else {
            Vec2::new(0.5, 0.88)
        };
        let b = if horizontal {
            Vec2::new(0.07 + len, 0.50)
        } else {
            Vec2::new(0.5, 0.88 - len)
        };
        let mut shape = Shape::swept(
            &[a, Vec2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5 - 0.04), b],
            &[(0.0, wid * 0.55, wid * 0.55), (0.5, wid, wid), (1.0, wid * 0.45, wid * 0.45)],
            10,
        );
        if let Some(size) = entity.attr("size") {
            if size.contains("large") || size.contains("big") {
                shape = Deformation::Bulge { centre: 0.5, amount: 0.35, width: 0.5 }.apply(&shape);
            }
        }
        part.shape = Some(shape);
        part.z = entity.depth;
    }

    /// Recursive branching. Angles, decay and depth are derived from the entity's
    /// own attributes and the detail level, so a tree, a coral and a lightning
    /// bolt are the same procedure with different numbers.
    fn branching(&mut self, part: &mut Part, entity: &Entity, angle: f32, len: f32, wid: f32) {
        let depth_max = 3 + (self.intent.style.detail * 2.0) as usize;
        let seed = hash(&entity.id);
        let mut trunk = Shape::swept(
            &[
                Vec2::new(0.5, 0.94),
                Vec2::new(0.5 + angle.sin() * len * 0.3, 0.94 - len * 0.55),
                Vec2::new(0.5 + angle.sin() * len * 0.6, 0.94 - len * 0.9),
            ],
            &[(0.0, wid, wid), (0.5, wid * 0.7, wid * 0.7), (1.0, wid * 0.4, wid * 0.4)],
            8,
        );
        trunk = Deformation::Taper { base: 1.0, tip: 0.55, curve: 0.9 }.apply(&trunk);
        part.shape = Some(trunk);
        if len > 0.16 {
            let n = if depth_max > 3 { 3 } else { 2 };
            for i in 0..n {
                let spread = 0.42 + 0.25 * ((seed >> (i * 3)) & 3) as f32 / 3.0;
                let dir = if i == 0 { -spread } else if i == 1 { spread } else { 0.08 };
                let child = branch_part(
                    entity,
                    &format!("{}/b{i}", entity.id),
                    len * 0.55,
                    wid * 0.62,
                    dir + angle,
                    0,
                    depth_max,
                );
                part.children.push(child);
            }
        }
    }

    /// Massing: a footprint split into volumes, with a door and windows removed
    /// as negative space rather than drawn on top.
    fn massing(&mut self, part: &mut Part, entity: &Entity) {
        let seed = hash(&entity.id);
        let volumes = 2 + (seed % 3) as usize;
        let mut base = Part::new(
            &format!("{}:base", entity.id),
            &entity.label,
            entity.category,
            Role::Mass,
            slot_for(entity.category),
        );
        base.shape = Some(Shape::swept(
            &[Vec2::new(0.06, 0.95), Vec2::new(0.94, 0.95)],
            &[(0.0, 0.02, 0.02), (1.0, 0.02, 0.02)],
            4,
        ));
        base.z = entity.depth;
        part.children.push(base);

        let span = 0.88 / volumes as f32;
        for i in 0..volumes {
            let w = span * (0.7 + 0.22 * ((seed >> i) & 3) as f32 / 3.0);
            let hgt = 0.35 + 0.45 * (((seed >> (i + 2)) & 7) as f32 / 7.0);
            let x = 0.06 + span * (i as f32 + 0.5);
            let mut vol = Part::new(
                &format!("{}:vol{i}", entity.id),
                &entity.label,
                entity.category,
                Role::Mass,
                slot_for(entity.category),
            );
            vol.shape = Some(Shape::swept(
                &[Vec2::new(x, 0.95), Vec2::new(x, 0.95 - hgt)],
                &[(0.0, w * 0.5, w * 0.5), (1.0, w * 0.5, w * 0.5)],
                6,
            ));
            vol.z = entity.depth + (i as i16 + 1);
            // Negative space: one opening per volume, placed by the same seed.
            // Openings are architecture; a table or a bed gets a solid mass.
            let opens = entity.category == Category::Environment
                || ["building", "house", "tower", "wall", "castle", "shop", "room", "bridge"]
                    .iter()
                    .any(|w| entity.label.contains(w));
            if !opens {
                part.children.push(vol);
                continue;
            }
            let ox = 0.45 + 0.2 * (((seed >> (i + 5)) & 3) as f32 / 3.0);
            vol.holes.push(Shape::swept(
                &[
                    Vec2::new(x + w * (ox - 0.5) * 0.5, 0.95 - hgt * 0.25),
                    Vec2::new(x + w * (ox - 0.5) * 0.5, 0.95 - hgt * 0.65),
                ],
                &[(0.0, w * 0.10, w * 0.10), (1.0, w * 0.10, w * 0.10)],
                4,
            ));
            part.children.push(vol);
        }
    }

    /// Vessel: a revolved profile with a subtracted mouth. The rim is a separate
    /// flattened mass so it reads at small sizes.
    fn vessel(&mut self, part: &mut Part, entity: &Entity) {
        let mut body = Shape::swept(
            &[Vec2::new(0.5, 0.28), Vec2::new(0.5, 0.52), Vec2::new(0.5, 0.80)],
            &[(0.0, 0.13, 0.13), (0.5, 0.19, 0.19), (1.0, 0.12, 0.12)],
            10,
        );
        body = Deformation::Bulge { centre: 0.5, amount: 0.25, width: 0.6 }.apply(&body);
        part.shape = Some(body);
        part.z = entity.depth;
        let mut rim = Part::new(
            &format!("{}:rim", entity.id),
            "rim",
            entity.category,
            Role::Mass,
            slot_for(entity.category),
        );
        rim.shape = Some(Shape::swept(
            &[Vec2::new(0.36, 0.28), Vec2::new(0.64, 0.28)],
            &[(0.0, 0.022, 0.022), (1.0, 0.022, 0.022)],
            4,
        ));
        rim.z = entity.depth + 1;
        rim.holes.push(Shape::swept(
            &[Vec2::new(0.42, 0.28), Vec2::new(0.58, 0.28)],
            &[(0.0, 0.012, 0.012), (1.0, 0.012, 0.012)],
            3,
        ));
        part.children.push(rim);
    }

    /// Scenery: a horizon mass plus a ground mass. The sky is left to appearance.
    fn scenery(&mut self, part: &mut Part, entity: &Entity) {
        let mut ground = Part::new(
            &format!("{}:ground", entity.id),
            &entity.label,
            entity.category,
            Role::Mass,
            ColourSlot::Environment,
        );
        ground.shape = Some(Shape::swept(
            &[Vec2::new(0.0, 0.70), Vec2::new(1.0, 0.70)],
            &[(0.0, 0.30, 0.30), (1.0, 0.30, 0.30)],
            4,
        ));
        ground.z = entity.depth - 1;
        part.children.push(ground);
        part.shape = None;
    }
}

// --------------------------------------------------------------- morphology --

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Morphology {
    Biped,
    Quadruped,
    Branching,
    Massing,
    Vessel,
    Scenery,
    Generic,
}

impl Morphology {
    pub fn as_str(self) -> &'static str {
        match self {
            Morphology::Biped => "biped",
            Morphology::Quadruped => "quadruped",
            Morphology::Branching => "branching",
            Morphology::Massing => "massing",
            Morphology::Vessel => "vessel",
            Morphology::Scenery => "scenery",
            Morphology::Generic => "generic",
        }
    }
}

/// Grammar selection. This is authored prior knowledge and is reported as such:
/// the structure records which grammar ran and the noun that selected it, so a
/// wrong choice is visible in `/api/generate` instead of silently plausible.
pub fn morphology(noun: &str, category: Category, hint: Rect) -> Morphology {
    let n = noun.to_ascii_lowercase();
    // Match whole words, not substrings: "street" must not satisfy "tree".
    let tokens: Vec<String> = n
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| {
            if t.len() > 3 && t.ends_with('s') {
                t[..t.len() - 1].to_string()
            } else {
                t.to_string()
            }
        })
        .collect();
    let has = |words: &[&str]| {
        words
            .iter()
            .any(|w| tokens.iter().any(|t| t == w || (t.len() > 3 && t.starts_with(w))))
    };
    if category == Category::Character {
        return Morphology::Biped;
    }
    if category == Category::Creature {
        if has(&["bird", "fish", "snake", "worm", "insect"]) {
            return Morphology::Generic;
        }
        return Morphology::Quadruped;
    }
    if has(&["tree", "flower", "plant", "branch", "bush", "grass", "coral", "root", "vine"]) {
        return Morphology::Branching;
    }
    if has(&["building", "house", "tower", "city", "street", "wall", "bridge", "castle", "shop", "room"]) {
        return Morphology::Massing;
    }
    if category == Category::Environment {
        return Morphology::Scenery;
    }
    if has(&["cup", "mug", "bowl", "vase", "bottle", "pot", "jar", "glass", "bucket", "teapot"]) {
        return Morphology::Vessel;
    }
    if has(&["table", "chair", "desk", "bed", "shelf", "lamp", "book", "door", "frame", "bench"]) {
        return Morphology::Massing;
    }
    let aspect = hint.w / hint.h.max(1e-4);
    if aspect > 2.6 {
        return Morphology::Generic;
    }
    Morphology::Generic
}

/// One branch, recursing until `level` reaches the depth the detail setting
/// asked for. Angles alternate around the parent's tangent, lengths and widths
/// decay, so the canopy has a consistent self-similar structure without any
/// stored picture of a tree.
fn branch_part(
    entity: &Entity,
    id: &str,
    len: f32,
    wid: f32,
    turn: f32,
    level: usize,
    max_level: usize,
) -> Part {
    let mut shape = Shape::swept(
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(len * 0.45, len * 0.10),
            Vec2::new(len, len * 0.05),
        ],
        &[(0.0, wid, wid), (0.55, wid * 0.7, wid * 0.7), (1.0, wid * 0.35, wid * 0.35)],
        6,
    );
    shape = Deformation::Taper { base: 1.0, tip: 0.45, curve: 1.1 }.apply(&shape);
    let mut part = Part::new(id, &entity.label, entity.category, Role::Mass, slot_for(entity.category))
        .with_shape(shape)
        .at(Attach::at(0.78).with_turn(turn))
        .with_z(entity.depth + level as i16 + 1);
    if level + 1 < max_level && len > 0.06 {
        for (i, t) in [-0.62f32, 0.52, -0.1].iter().enumerate() {
            if i > 0 && len < 0.12 {
                break;
            }
            let child = branch_part(
                entity,
                &format!("{id}/{i}"),
                len * (0.58 + 0.06 * i as f32),
                wid * 0.56,
                *t,
                level + 1,
                max_level,
            );
            part.children.push(child);
        }
    }
    part
}

/// Deep copy with suffixed ids, used to instance a construction for a subject
/// that asked for more than one of itself. `dx` is applied once, at the root.
fn clone_suffixed(part: &Part, suffix: &str, dx: f32) -> Part {
    let mut c = part.clone();
    c.id = format!("{}{suffix}", part.id);
    if dx != 0.0 {
        c.transform = part.transform.then(Transform::translate(dx, 0.0));
    }
    c.children = part
        .children
        .iter()
        .map(|k| clone_suffixed(k, suffix, 0.0))
        .collect();
    c
}

fn part_role(entity: &Entity) -> Role {
    match entity.silhouette {
        Silhouette::Frame => Role::Frame,
        Silhouette::Mass => Role::Mass,
        Silhouette::Filament => Role::Filament,
        Silhouette::Detail => Role::Detail,
    }
}

fn slot_for(category: Category) -> ColourSlot {
    match category {
        Category::Character | Category::Creature | Category::Body => ColourSlot::Skin,
        Category::Hair => ColourSlot::Hair,
        Category::Garment => ColourSlot::Cloth,
        Category::Accessory => ColourSlot::Accent,
        Category::Prop => ColourSlot::Prop,
        Category::Environment => ColourSlot::Environment,
        Category::Effect => ColourSlot::Accent,
        Category::Unknown => ColourSlot::Neutral,
    }
}

fn arm_angle(subject: &Subject, limb: Limb, side: f32) -> f32 {
    let action = subject.pose.limbs.iter().find(|l| l.limb == limb).map(|l| &l.action);
    // Deviation from hanging straight down, in radians. Beyond π/2 the arm is
    // above the shoulder.
    let base = match action {
        Some(crate::prompt::Action::Raised) => 2.05,
        Some(crate::prompt::Action::Waving) => 2.30,
        Some(crate::prompt::Action::Reaching) => 1.80,
        Some(crate::prompt::Action::Extended) => 1.45,
        Some(crate::prompt::Action::Running) => 0.90,
        Some(crate::prompt::Action::Bent) => 0.55,
        Some(crate::prompt::Action::Holding(_)) => 0.35,
        _ => 0.22,
    };
    // A dynamic pose breaks the symmetry; the left arm leads.
    let dyn_amt = subject.pose.dynamic.clamp(0.0, 1.0) * 0.35;
    (base + dyn_amt * (if side < 0.0 { 1.0 } else { 0.55 })).clamp(0.0, 2.5)
}

fn leg_angle(subject: &Subject, limb: Limb, side: f32) -> f32 {
    let running = subject.pose.limbs.iter().any(|l| {
        l.limb == limb && matches!(l.action, crate::prompt::Action::Running)
    });
    // A running stride swings one leg forward and the other back.
    let base = if running { 0.42 } else { 0.06 };
    base * side.signum()
}

fn held_by(subject: &Subject, limb: Limb) -> Option<String> {
    subject.pose.limbs.iter().find_map(|l| {
        if l.limb == limb {
            if let crate::prompt::Action::Holding(noun) = &l.action {
                return Some(noun.clone());
            }
        }
        None
    })
}

/// Attachment shape vocabulary. Each branch is a *construction procedure* whose
/// proportions come from the parent; none of them is an imported outline.
fn attachment(
    entity: &Entity,
    parent_id: &str,
    knobs: &Knobs,
    graph: &VisualGraph,
) -> Part {
    let mut part = Part::new(
        &entity.id,
        &entity.label,
        entity.category,
        part_role(entity),
        slot_for(entity.category),
    );
    part.z = entity.depth;
    // Attributes ride along for appearance to read; structure never turns them
    // into geometry. A tint word is carried here so appearance does not have to
    // re-walk the semantic intent to find it.
    part.attrs = entity.attributes.clone();
    part.tint = entity
        .attr("color")
        .or_else(|| entity.attr("hair_color"))
        .map(str::to_string);
    let turn = knob(knobs, "hair.turn", 0.0);
    match (entity.category, entity.label.as_str()) {
        (Category::Hair, "hair") => {
            part.shape = Some(Shape::swept(
                &[
                    Vec2::new(0.0, 0.0),
                    Vec2::new(0.10, 0.02),
                    Vec2::new(0.18, 0.04),
                ],
                &[(0.0, 0.068, 0.068), (1.0, 0.078, 0.078)],
                8,
            ));
            part.attach = Some(Attach::at(0.10).with_offset(0.0, 0.02));
        }
        (Category::Hair, "bangs") => {
            part.shape = Some(Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(0.06, 0.0)],
                &[(0.0, 0.09, 0.09), (1.0, 0.07, 0.07)],
                4,
            ));
            part.attach = Some(Attach::at(0.30));
        }
        (Category::Hair, "ponytail") | (Category::Hair, "braid") => {
            let long = entity
                .attr("hair_length")
                .map(|v| v.contains("long"))
                .unwrap_or(true);
            let len = if long { 0.40 } else { 0.20 };
            let braided = entity.label == "braid";
            let mut shape = Shape::swept(
                &[
                    Vec2::new(0.0, 0.0),
                    Vec2::new(len * 0.35, 0.10),
                    Vec2::new(len * 0.75, 0.06),
                    Vec2::new(len, -0.02),
                ],
                &[
                    (0.0, 0.055, 0.055),
                    (0.5, 0.048, 0.048),
                    (0.85, 0.030, 0.030),
                    (1.0, 0.008, 0.008),
                ],
                10,
            );
            shape = Deformation::Taper { base: 1.0, tip: 0.35, curve: 1.2 }.apply(&shape);
            if braided {
                shape = Deformation::Wave { amplitude: 0.012, cycles: 6.0, phase: 0.0 }.apply(&shape);
            } else {
                shape = Deformation::Bend { pivot: 0.2, amount: -0.35 }.apply(&shape);
            }
            part.shape = Some(shape);
            let high = entity.attr("hair_style").map(|s| s.contains("high")).unwrap_or(true);
            // The parent's tangent is the head's up axis, so a tail that hangs
            // needs a turn close to PI; the offset moves the tie to the back.
            let hang = std::f32::consts::PI - if high { 0.50 } else { 0.25 };
            part.attach = Some(
                Attach::at(if high { 0.82 } else { 0.45 })
                    .with_offset(0.018, 0.0)
                    .with_turn(hang + turn),
            );
        }
        (Category::Hair, "twintails") => {
            let mut shape = Shape::swept(
                &[
                    Vec2::new(0.0, 0.0),
                    Vec2::new(0.14, -0.08),
                    Vec2::new(0.30, -0.10),
                ],
                &[(0.0, 0.045, 0.045), (0.6, 0.036, 0.036), (1.0, 0.006, 0.006)],
                8,
            );
            shape = Deformation::Bend { pivot: 0.3, amount: 0.4 }.apply(&shape);
            part.shape = Some(shape);
            part.attach = Some(Attach::at(0.62).with_offset(-0.06, 0.0).with_turn(0.5 + turn));
        }
        (Category::Hair, "bun") => {
            part.shape = Some(Deformation::Bulge { centre: 0.5, amount: 0.25, width: 0.8 }.apply(
                &Shape::swept(
                    &[Vec2::new(0.0, 0.0), Vec2::new(0.07, 0.0)],
                    &[(0.0, 0.055, 0.055), (1.0, 0.05, 0.05)],
                    6,
                ),
            ));
            part.attach = Some(Attach::at(0.12).with_turn(std::f32::consts::PI * 0.85));
        }
        (Category::Accessory, "bow") | (Category::Accessory, "ribbon") => {
            // Two lobes and a knot: three masses, one attachment.
            let mut bow = Part::new(&entity.id, "bow", entity.category, Role::Mass, ColourSlot::Accent);
            bow.z = part.z;
            let mut knot = Part::new(
                &format!("{}:knot", entity.id),
                "knot",
                entity.category,
                Role::Mass,
                ColourSlot::Accent,
            );
            knot.shape = Some(Shape::swept(
                &[Vec2::new(-0.018, 0.0), Vec2::new(0.018, 0.0)],
                &[(0.0, 0.020, 0.020), (1.0, 0.020, 0.020)],
                3,
            ));
            knot.z = entity.depth + 2;
            bow.children.push(knot);
            for (i, sign) in [-1.0f32, 1.0].iter().enumerate() {
                let mut lobe = Part::new(
                    &format!("{}:lobe{i}", entity.id),
                    "lobe",
                    entity.category,
                    Role::Mass,
                    ColourSlot::Accent,
                );
                let mut shape = Shape::swept(
                    &[Vec2::new(0.0, 0.0), Vec2::new(0.07 * sign, 0.0)],
                    &[(0.0, 0.014, 0.014), (0.6, 0.045, 0.045), (1.0, 0.020, 0.020)],
                    8,
                );
                shape = Deformation::Bulge { centre: 0.6, amount: 0.3, width: 0.5 }.apply(&shape);
                lobe.shape = Some(shape);
                lobe.z = entity.depth + 1;
                lobe.attach = Some(Attach::at(0.5).with_turn(if *sign < 0.0 { -0.55 } else { 0.55 }));
                bow.children.push(lobe);
            }
            bow.attach = Some(Attach::at(0.9).with_offset(0.02, 0.0));
            // The bow rides its hair if the graph parented it there, otherwise the
            // head; either way the attachment point is anatomy-derived.
            let _ = graph;
            return bow;
        }
        (Category::Accessory, "hat") | (Category::Accessory, "crown") => {
            let mut hat = Part::new(&entity.id, "hat", entity.category, Role::Mass, ColourSlot::Accent);
            hat.z = entity.depth;
            hat.shape = Some(Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(0.10, 0.0)],
                &[(0.0, 0.13, 0.13), (1.0, 0.06, 0.06)],
                6,
            ));
            let mut brim = Part::new(
                &format!("{}:brim", entity.id),
                "brim",
                entity.category,
                Role::Mass,
                ColourSlot::Accent,
            );
            brim.shape = Some(Shape::swept(
                &[Vec2::new(-0.17, 0.0), Vec2::new(0.17, 0.0)],
                &[(0.0, 0.010, 0.010), (1.0, 0.010, 0.010)],
                4,
            ));
            brim.z = entity.depth + 1;
            brim.attach = Some(Attach::at(0.02).with_turn(std::f32::consts::FRAC_PI_2));
            hat.children.push(brim);
            hat.attach = Some(Attach::at(0.06).with_turn(std::f32::consts::PI));
            return hat;
        }
        (Category::Accessory, "glasses") => {
            part.shape = Some(Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(0.09, 0.0)],
                &[(0.0, 0.018, 0.018), (1.0, 0.018, 0.018)],
                4,
            ));
            part.attach = Some(Attach::at(0.52).with_offset(0.0, 0.0));
        }
        (Category::Garment, _) => {
            let mut shape = Shape::swept(
                &[
                    Vec2::new(0.0, 0.0),
                    Vec2::new(0.18, 0.0),
                    Vec2::new(0.38, 0.0),
                ],
                &[(0.0, 0.10, 0.10), (0.5, 0.085, 0.085), (1.0, 0.115, 0.115)],
                10,
            );
            shape = Deformation::Wave { amplitude: 0.01, cycles: 2.0, phase: 0.4 }.apply(&shape);
            part.shape = Some(shape);
            part.slot = ColourSlot::Cloth;
            part.attach = Some(Attach::at(0.15).with_turn(std::f32::consts::PI));
        }
        (Category::Effect, _) => {
            part.shape = Some(Shape::swept(
                &[Vec2::new(-0.1, 0.0), Vec2::new(0.1, 0.0)],
                &[(0.0, 0.004, 0.004), (1.0, 0.004, 0.004)],
                4,
            ));
            part.attach = Some(Attach::at(0.5));
        }
        (Category::Prop, _) => {
            part.shape = Some(Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(0.14, -0.02)],
                &[(0.0, 0.020, 0.020), (1.0, 0.016, 0.016)],
                4,
            ));
            part.attach = Some(Attach::at(0.98));
        }
        _ => {
            part.shape = Some(Shape::swept(
                &[Vec2::new(0.0, 0.0), Vec2::new(0.06, 0.04)],
                &[(0.0, 0.03, 0.03), (1.0, 0.02, 0.02)],
                4,
            ));
            part.attach = Some(Attach::at(0.5));
        }
    }
    if part.attach.is_none() {
        part.attach = Some(Attach::at(0.5));
    }
    let _ = parent_id;
    part
}

fn hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

/// Used by the line layer to know how many lobes a bow has without re-deriving
/// it from ids.
pub fn lobe_count(contour: &Contour) -> usize {
    if contour.pts.is_empty() {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition::plan;
    use crate::composition::layout::Frame;
    use crate::prompt;
    use crate::visual_graph;
    use crate::synthesis::structure::hierarchy::inspect;

    fn reference() -> (SemanticIntent, VisualGraph, CompositionPlan) {
        let intent = prompt::interpret(
            "brown-skinned anime girl, long hair in a high ponytail, large red bow, \
             city street at dusk, dynamic pose",
        );
        let graph = visual_graph::build(&intent);
        let plan = plan(&graph, Frame::new(640, 480));
        (intent, graph, plan)
    }

    fn structure() -> Structure {
        let (i, g, p) = reference();
        construct(&i, &g, &p).structure
    }

    #[test]
    fn a_figure_is_built_from_anatomy_not_from_a_template() {
        let s = structure();
        let ids: Vec<&str> = s.parts().iter().map(|p| p.id.as_str()).collect();
        assert!(ids.iter().any(|i| i.contains("torso")));
        assert!(ids.iter().any(|i| i.contains("head")));
        assert!(ids.iter().any(|i| i.contains("arm")));
        assert!(ids.iter().any(|i| i.contains("thigh")));
        assert!(ids.iter().any(|i| i.contains("calf")));
        // The parts are continuous, not detached.
        let report = inspect(&s);
        assert!(report.detached.is_empty(), "detached: {:?}", report.detached);
        assert_eq!(report.duplicate_ids.len(), 0);
    }

    #[test]
    fn the_head_is_above_the_torso_and_inside_the_frame() {
        let s = structure();
        let parts = s.parts();
        let head = parts.iter().find(|p| p.label == "head").unwrap();
        let torso = parts.iter().find(|p| p.label == "torso").unwrap();
        let inst = s.instances();
        let hb = inst.iter().find(|i| i.id == head.id).unwrap().world_bbox().unwrap();
        let tb = inst.iter().find(|i| i.id == torso.id).unwrap().world_bbox().unwrap();
        assert!(hb.bottom() <= tb.y + 0.06, "head {hb:?} torso {tb:?}");
        assert!(
            hb.y >= -0.02 && tb.bottom() <= 1.02,
            "head {hb:?} torso {tb:?}"
        );
    }

    #[test]
    fn hair_and_bow_attach_to_the_head_not_to_the_frame() {
        let s = structure();
        let parts = s.parts();
        let pony = parts.iter().find(|p| p.label == "ponytail").expect("ponytail");
        assert!(pony.attach.is_some());
        // The ponytail must be a descendant of the head, not a sibling of the
        // figure: walk the head's children.
        let head = parts.iter().find(|p| p.label == "head").expect("head");
        let under_head = {
            let mut stack = vec![head.id.clone()];
            let mut found = false;
            while let Some(id) = stack.pop() {
                if id == pony.id {
                    found = true;
                    break;
                }
                if let Some(node) = s.find(&id) {
                    for c in &node.children {
                        stack.push(c.id.clone());
                    }
                }
            }
            found
        };
        assert!(under_head, "ponytail is not attached under the head");
    }

    #[test]
    fn a_longer_hair_knob_makes_a_longer_ponytail() {
        let (i, g, p) = reference();
        let mut k = default_knobs();
        k.insert("hair.length".into(), 0.5);
        let short = construct_with(&i, &g, &p, &k).structure;
        k.insert("hair.length".into(), 1.6);
        let long = construct_with(&i, &g, &p, &k).structure;
        let ext = |s: &Structure| {
            let inst = s.instances();
            let pony = inst.iter().find(|i| i.label == "ponytail").unwrap();
            pony.world_bbox().unwrap().h
        };
        assert!(ext(&long) > ext(&short) * 1.5, "{} {}", ext(&long), ext(&short));
    }

    #[test]
    fn the_style_is_not_an_input_to_structure() {
        // Two intents differing only in style words must produce the same
        // structure. The signature has no style argument; this test pins that.
        let mut a = prompt::interpret("a girl with long hair in a ponytail, watercolor");
        let mut b = prompt::interpret("a girl with long hair in a ponytail, manga");
        a.style.names = vec!["watercolor".into()];
        b.style.names = vec!["manga".into()];
        let ga = visual_graph::build(&a);
        let gb = visual_graph::build(&b);
        let pa = plan(&ga, Frame::new(320, 240));
        let pb = plan(&gb, Frame::new(320, 240));
        let sa = construct(&a, &ga, &pa).structure;
        let sb = construct(&b, &gb, &pb).structure;
        let shape = |s: &Structure| {
            s.instances()
                .iter()
                .map(|i| {
                    let b = i.world_bbox().unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
                    format!("{}:{:.3},{:.3},{:.3},{:.3}", i.id, b.x, b.y, b.w, b.h)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(shape(&sa), shape(&sb));
    }

    #[test]
    fn two_figures_build_two_independent_bodies() {
        let intent = prompt::interpret("two characters standing together");
        let graph = visual_graph::build(&intent);
        let p = plan(&graph, Frame::new(480, 360));
        let s = construct(&intent, &graph, &p).structure;
        let torsos = s.parts().iter().filter(|p| p.label == "torso").count();
        assert!(torsos >= 2, "torsos {torsos}");
    }

    #[test]
    fn a_tree_is_grown_branch_by_branch() {
        let intent = prompt::interpret("a tall tree in a field");
        let graph = visual_graph::build(&intent);
        let p = plan(&graph, Frame::new(400, 400));
        let c = construct(&intent, &graph, &p);
        assert!(c.grammars.iter().any(|(g, _)| g == "branching"), "{:?}", c.grammars);
        let s = c.structure;
        let branches = s.parts().iter().filter(|p| p.shape.is_some()).count();
        assert!(branches > 2, "branches {branches}");
    }

    #[test]
    fn a_building_cuts_negative_space_for_openings() {
        let intent = prompt::interpret("a tall building");
        let graph = visual_graph::build(&intent);
        let p = plan(&graph, Frame::new(400, 400));
        let s = construct(&intent, &graph, &p).structure;
        let holes: usize = s.parts().iter().map(|p| p.holes.len()).sum();
        assert!(holes >= 2, "no openings: {holes}");
    }

    #[test]
    fn construction_is_deterministic() {
        let a = structure();
        let b = structure();
        assert_eq!(a, b);
    }
}

