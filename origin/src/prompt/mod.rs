//! Prompt → semantic intent.
//!
//! Six responsibilities, one pipeline:
//!
//! | module       | responsibility                                          |
//! |--------------|---------------------------------------------------------|
//! | `parse`      | split prose into clauses, read `(x:1.4)` weights         |
//! | `tags`       | lexicon, and the rule binding a property to a noun       |
//! | `relations`  | prepositions and verbs → relations between nouns         |
//! | `normalize`  | one value per key, counts, recorded contradictions        |
//! | `semantic`   | the type contract every later stage reads                |
//! | `mod` (here) | assembly: nouns → subjects → components, with owners     |
//!
//! The assembly is deliberately the least clever part. It has one job the
//! modules below it cannot do: decide *which entity owns a property*, and record
//! it so the graph can be checked. Ownership is carried as an `Owner` while the
//! clauses are read, then applied in one pass, because an attribute that is
//! assigned while the subject list is still growing would bind to whichever
//! subject happened to be last.
//!
//! `intent::assemble` lives here rather than in its own file: a module that only
//! re-exports a function is a module that will drift out of step with its
//! caller.

pub mod normalize;
pub mod parse;
pub mod relations;
pub mod semantic;
pub mod tags;
pub mod viscera_bridge;

use std::collections::BTreeMap;

pub use relations::{Proposition, RelKind};
pub use semantic::*;
pub use tags::{AttrKey, Category};

/// Which entity a property belongs to while clauses are still being read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Subject(usize),
    Component(usize, usize),
    Scene,
}

/// Read a prompt into the intent the rest of the pipeline consumes.
pub fn interpret(source: &str) -> SemanticIntent {
    let src = parse::read(source);
    let mut subjects: Vec<Subject> = Vec::new();
    let mut scene = SceneIntent::default();
    let mut style_bindings: Vec<(AttrKey, String, f32)> = Vec::new();
    let mut frame_bindings: Vec<(AttrKey, String, f32)> = Vec::new();
    let mut scene_bindings: Vec<(AttrKey, String, f32)> = Vec::new();
    let mut pending: Vec<(Owner, AttrKey, String, f32)> = Vec::new();
    let mut unplaced: Vec<String> = Vec::new();
    let mut pose_words: Vec<(usize, String)> = Vec::new();
    let mut bound_nouns = 0usize;
    let mut notes: Vec<String> = Vec::new();
    let mut environment_nouns: Vec<String> = Vec::new();

    for clause in &src.positive {
        let facts = tags::read(&clause.words);
        for w in tags::unplaced(&clause.words) {
            if !unplaced.contains(&w) {
                unplaced.push(w);
            }
        }

        // 1. Every noun in the clause becomes, or joins, an entity.
        let mut owners: Vec<Owner> = Vec::with_capacity(facts.nouns.len());
        for bound in &facts.nouns {
            bound_nouns += 1;
            if bound.category.is_figure() {
                let count = normalize::count_in(&clause.words).unwrap_or(1);
                let s = new_subject(&subjects, bound.noun, bound.category, count);
                subjects.push(s);
                owners.push(Owner::Subject(subjects.len() - 1));
            } else if bound.category == Category::Environment {
                environment_nouns.push(bound.noun.to_string());
                scene.environment = Some(Component {
                    id: "scene/environment".into(),
                    noun: bound.noun.to_string(),
                    category: bound.category,
                    parent: "scene".into(),
                    attributes: BTreeMap::new(),
                    importance: 0.45,
                });
                owners.push(Owner::Scene);
            } else if bound.category == Category::Effect {
                if !scene.effects.contains(&bound.noun.to_string()) {
                    scene.effects.push(bound.noun.to_string());
                }
                owners.push(Owner::Scene);
            } else if bound.category.is_attachment() {
                // Hair, a garment or an accessory with no figure yet: the figure
                // is implied. Saying so is better than dropping the hair.
                if subjects.is_empty() {
                    subjects.push(new_subject(&subjects, "character", Category::Character, 1));
                    notes.push("figure implied by a part with no subject".into());
                }
                let si = subjects.len() - 1;
                let ci = add_component(&mut subjects[si], bound.noun, bound.category);
                owners.push(Owner::Component(si, ci));
            } else {
                // A prop stands on its own. `a mug on a desk` is a still life, and
                // inventing a head and a torso for it was wrong: the object is the
                // entity, with no anatomy.
                let mut s = new_subject(&subjects, bound.noun, bound.category, 1);
                s.importance = 0.8;
                subjects.push(s);
                owners.push(Owner::Subject(subjects.len() - 1));
            }
        }

        // 2. Every property binds to the owner of the noun it was attached to.
        let fallback = subjects.len().checked_sub(1).map(Owner::Subject);
        for attr in &facts.attrs {
            let value = attr.value.to_string();
            let key = attr.key;
            if key.is_scene() {
                scene_bindings.push((key, value, clause.weight));
                continue;
            }
            if key.is_style() {
                style_bindings.push((key, value, clause.weight));
                continue;
            }
            if key == AttrKey::Framing {
                frame_bindings.push((key, value, clause.weight));
                continue;
            }
            if key == AttrKey::Pose {
                let si = match attr.noun.and_then(|k| owners.get(k)).copied() {
                    Some(Owner::Subject(si)) => si,
                    Some(Owner::Component(si, _)) => si,
                    _ => subjects.len().saturating_sub(1),
                };
                pose_words.push((si, value));
                continue;
            }
            // The owner is exactly the entity the attribute's noun produced: a
            // property of a part stays on the part. Collapsing it to the subject
            // here would undo the binding the lexicon just computed.
            let owner = attr
                .noun
                .and_then(|k| owners.get(k))
                .copied()
                .or(fallback);
            if let Some(o) = owner {
                pending.push((o, key, value, clause.weight));
            }
        }
    }

    if !environment_nouns.is_empty() && environment_nouns.len() > 1 {
        notes.push(format!(
            "environment nouns {}: using '{}'",
            environment_nouns.join(", "),
            environment_nouns.last().cloned().unwrap_or_default()
        ));
    }

    // 3. Group, merge and apply. One value per key, contradictions recorded.
    let mut groups: BTreeMap<String, Vec<(AttrKey, String, f32)>> = BTreeMap::new();
    for (owner, key, value, weight) in pending {
        let id = match owner {
            Owner::Subject(si) => subjects[si].id.clone(),
            Owner::Component(si, ci) => subjects[si].components[ci].id.clone(),
            Owner::Scene => "scene/environment".to_string(),
        };
        groups.entry(id).or_default().push((key, value, weight));
    }
    let mut conflicts: Vec<String> = Vec::new();
    for (id, list) in groups {
        let (attrs, mut found) = normalize::merge(&list);
        conflicts.append(&mut found);
        assign(&mut subjects, &mut scene, &id, attrs);
    }

    // 4. Relations, then re-parent the components they describe.
    let relations = relations::extract(&src.positive);
    reparent(&mut subjects, &relations);

    // 5. Pose, from the pose words and from what a hand holds.
    apply_pose(&mut subjects, &pose_words, &relations);

    // 6. Style and framing.
    let style = read_style(&style_bindings);
    let composition = read_composition(&frame_bindings);
    for (key, value, _) in &scene_bindings {
        match key {
            AttrKey::Lighting if !scene.lighting.contains(value) => scene.lighting.push(value.clone()),
            AttrKey::Mood if !scene.mood.contains(value) => scene.mood.push(value.clone()),
            _ => {}
        }
    }

    for s in &mut subjects {
        s.pose.descriptors.sort();
        s.pose.descriptors.dedup();
    }

    let negatives: Vec<String> = src
        .negative
        .iter()
        .map(|c| c.text.clone())
        .filter(|t| !t.is_empty())
        .collect();

    let mut intent = SemanticIntent {
        source: source.to_string(),
        subjects,
        scene,
        style,
        composition,
        relations,
        negatives,
        unplaced,
        conflicts,
        bound_nouns,
        note: String::new(),
    };
    if intent.subjects.is_empty() && intent.scene.environment.is_none() {
        notes.push("nothing placeable in the prompt".into());
    }
    intent.note = format!(
        "{} subject(s), {} component(s), {}/{} nouns bound, {} unplaced word(s), {} conflict(s){}",
        intent.subjects.len(),
        intent.all_components().len(),
        intent.bound_nouns,
        intent.bound_nouns + intent.unplaced.len(),
        intent.unplaced.len(),
        intent.conflicts.len(),
        if notes.is_empty() {
            String::new()
        } else {
            format!("; {}", notes.join("; "))
        },
    );
    intent
}

fn new_subject(existing: &[Subject], noun: &str, category: Category, count: u8) -> Subject {
    Subject {
        id: format!("char-{}", existing.len() + 1),
        noun: noun.to_string(),
        category,
        count,
        attributes: BTreeMap::new(),
        components: Vec::new(),
        pose: Pose::default(),
        importance: 1.0,
    }
}

fn add_component(subject: &mut Subject, noun: &str, category: Category) -> usize {
    // `long hair` and `short hair` describe one hair, not two. Merging by noun is
    // what lets the normaliser see the contradiction.
    if let Some(i) = subject
        .components
        .iter()
        .position(|c| c.noun == noun && c.category == category)
    {
        return i;
    }
    let base = format!("{}/{}", subject.id, noun);
    let mut id = base.clone();
    let mut n = 2;
    while subject.components.iter().any(|c| c.id == id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    subject.components.push(Component {
        id,
        noun: noun.to_string(),
        category,
        parent: subject.id.clone(),
        attributes: BTreeMap::new(),
        importance: importance_for(category),
    });
    subject.components.len() - 1
}

fn importance_for(category: Category) -> f32 {
    match category {
        Category::Hair => 0.80,
        Category::Accessory => 0.72,
        Category::Garment => 0.60,
        Category::Effect => 0.30,
        Category::Prop => 0.55,
        _ => 0.50,
    }
}

fn assign(
    subjects: &mut [Subject],
    scene: &mut SceneIntent,
    id: &str,
    attrs: BTreeMap<AttrKey, Attribute>,
) {
    for s in subjects.iter_mut() {
        if s.id == id {
            s.attributes = attrs;
            return;
        }
        if let Some(c) = s.components.iter_mut().find(|c| c.id == id) {
            c.attributes = attrs;
            return;
        }
    }
    if let Some(e) = scene.environment.as_mut() {
        if e.id == id {
            e.attributes = attrs;
        }
    }
}

/// `bow attached to ponytail`, `ponytail attached to hair` — the hierarchy the
/// structure solver needs so a ponytail moves with the head.
fn reparent(subjects: &mut [Subject], relations: &[Proposition]) {
    for s in subjects.iter_mut() {
        let ids: Vec<(String, String)> = s
            .components
            .iter()
            .map(|c| (c.noun.clone(), c.id.clone()))
            .collect();
        let lookup = |noun: &str| -> Option<String> {
            ids.iter().find(|(n, _)| n == noun).map(|(_, id)| id.clone())
        };
        let updates: Vec<(usize, String)> = relations
            .iter()
            .filter(|p| matches!(p.kind, RelKind::AttachedTo | RelKind::PartOf))
            .filter_map(|p| {
                let child = lookup(&p.from)?;
                let parent = lookup(&p.to)?;
                let ci = s.components.iter().position(|c| c.id == child)?;
                if ci == usize::MAX || child == parent {
                    return None;
                }
                Some((ci, parent))
            })
            .collect();
        for (ci, parent) in updates {
            s.components[ci].parent = parent;
        }
    }
}

fn apply_pose(
    subjects: &mut [Subject],
    words: &[(usize, String)],
    relations: &[Proposition],
) {
    for (si, subject) in subjects.iter_mut().enumerate() {
        let mut dynamic = 0.0f32;
        for (owner, word) in words.iter().filter(|(o, _)| *o == si) {
            let _ = owner;
            match word.as_str() {
                "dynamic" | "action" => dynamic = dynamic.max(1.0),
                "jumping" | "dancing" => dynamic = dynamic.max(0.8),
                "running" => dynamic = dynamic.max(0.7),
                "waving" | "reaching" | "turning" => dynamic = dynamic.max(0.45),
                "static" | "standing" | "sitting" => dynamic = dynamic.max(0.05),
                _ => {}
            }
            let limb = match word.as_str() {
                "waving" => Some((Limb::RightArm, Action::Waving)),
                "reaching" => Some((Limb::RightArm, Action::Reaching)),
                "running" => Some((Limb::RightLeg, Action::Running)),
                "jumping" => Some((Limb::LeftLeg, Action::Extended)),
                "dancing" => Some((Limb::RightArm, Action::Extended)),
                "sitting" => Some((Limb::LeftLeg, Action::Bent)),
                _ => None,
            };
            if let Some((limb, action)) = limb {
                if !subject.pose.limbs.iter().any(|l| l.limb == limb) {
                    subject.pose.limbs.push(LimbPose { limb, action });
                }
            }
        }
        // A hand holding something is a pose fact the relations already carry.
        for r in relations.iter().filter(|p| p.kind == RelKind::Held) {
            if !subject.components.iter().any(|c| c.noun == r.from) {
                continue;
            }
            if !subject.pose.limbs.iter().any(|l| l.limb == Limb::RightArm) {
                subject.pose.limbs.push(LimbPose {
                    limb: Limb::RightArm,
                    action: Action::Holding(r.from.clone()),
                });
                dynamic = dynamic.max(0.35);
            }
        }
        subject.pose.dynamic = dynamic.clamp(0.0, 1.0);
        for (_, word) in words.iter().filter(|(o, _)| *o == si) {
            subject.pose.descriptors.push(word.clone());
        }
    }
}

fn read_style(bindings: &[(AttrKey, String, f32)]) -> StyleIntent {
    let mut style = StyleIntent::default();
    let mut detail_set = false;
    for (key, value, _) in bindings {
        match key {
            AttrKey::Style => {
                if !style.names.contains(value) {
                    style.names.push(value.clone());
                }
                match value.as_str() {
                    "anime" | "manga" | "cel" => {
                        style.line = LineStyle::Clean;
                        style.shading = ShadingStyle::Cel;
                    }
                    "sketch" => {
                        style.line = LineStyle::Sketch;
                        style.shading = ShadingStyle::Soft;
                    }
                    "painterly" | "oil" | "watercolor" => {
                        style.line = LineStyle::Painterly;
                        style.shading = ShadingStyle::Painterly;
                    }
                    "flat" => {
                        style.line = LineStyle::None;
                        style.shading = ShadingStyle::Flat;
                    }
                    "lineart" | "ink" => {
                        style.line = LineStyle::Clean;
                        style.shading = ShadingStyle::Flat;
                    }
                    "photoreal" => {
                        style.line = LineStyle::None;
                        style.shading = ShadingStyle::Soft;
                    }
                    _ => {}
                }
            }
            AttrKey::Detail => {
                detail_set = true;
                style.detail = match value.as_str() {
                    "detailed" => 0.85,
                    "intricate" => 1.0,
                    "minimal" => 0.25,
                    "sparse" => 0.15,
                    _ => 0.5,
                };
            }
            _ => {}
        }
    }
    if !detail_set && style.shading == ShadingStyle::Cel {
        style.detail = 0.45;
    }
    style
}

fn read_composition(bindings: &[(AttrKey, String, f32)]) -> CompositionIntent {
    let mut c = CompositionIntent::default();
    for (_, value, _) in bindings {
        c.framing = match value.as_str() {
            "close_up" => Framing::CloseUp,
            "portrait" => Framing::Portrait,
            "cowboy" => Framing::Cowboy,
            "full_body" => Framing::FullBody,
            "wide" => Framing::Wide,
            "three_quarter" => Framing::ThreeQuarter,
            "high_angle" => {
                c.perspective = "high_angle".into();
                c.framing
            }
            "low_angle" => {
                c.perspective = "low_angle".into();
                c.framing
            }
            _ => c.framing,
        };
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROMPT: &str = "brown-skinned anime girl, long hair in a high ponytail, \
                          large red bow, city street at dusk, dynamic pose";

    #[test]
    fn the_example_prompt_becomes_a_hierarchy_not_a_bag_of_tags() {
        let i = interpret(PROMPT);
        assert_eq!(i.subjects.len(), 1);
        let s = &i.subjects[0];
        let nouns: Vec<&str> = s.components.iter().map(|c| c.noun.as_str()).collect();
        for want in ["hair", "ponytail", "bow"] {
            assert!(nouns.contains(&want), "missing {want} in {nouns:?}");
        }
        let hair = s.component("hair").unwrap();
        let ponytail = s.component("ponytail").unwrap();
        let bow = s.component("bow").unwrap();
        assert_eq!(ponytail.parent, hair.id, "ponytail rides on hair");
        assert_eq!(bow.parent, ponytail.id, "bow rides on the ponytail");
    }

    #[test]
    fn properties_land_on_the_part_they_describe() {
        let i = interpret(PROMPT);
        let s = &i.subjects[0];
        assert_eq!(s.attr(AttrKey::SkinTone).unwrap().value, "brown");
        assert_eq!(
            s.component("hair").unwrap().attr(AttrKey::HairLength).unwrap().value,
            "long"
        );
        assert_eq!(
            s.component("ponytail").unwrap().attr(AttrKey::HairStyle).unwrap().value,
            "high_ponytail"
        );
        let bow = s.component("bow").unwrap();
        assert_eq!(bow.attr(AttrKey::Size).unwrap().value, "large");
        assert_eq!(bow.attr(AttrKey::Color).unwrap().value, "red");
    }

    #[test]
    fn style_scene_and_pose_are_read_separately_from_the_subject() {
        let i = interpret(PROMPT);
        assert_eq!(i.style.names, vec!["anime"]);
        assert_eq!(i.style.shading, ShadingStyle::Cel);
        assert_eq!(i.scene.environment.as_ref().unwrap().noun, "street");
        assert!(i.scene.lighting.contains(&"dusk".to_string()));
        assert!(i.subjects[0].pose.dynamic > 0.9);
    }

    #[test]
    fn nothing_in_the_example_is_silently_dropped() {
        let i = interpret(PROMPT);
        assert!(i.unplaced.is_empty(), "unplaced: {:?}", i.unplaced);
        assert!(i.coverage() >= 0.999);
    }

    #[test]
    fn a_conflict_is_recorded_not_hidden() {
        let i = interpret("a girl, long hair, short hair:2.0");
        assert_eq!(i.subjects[0].components[0].attr(AttrKey::HairLength).unwrap().value, "short");
        assert!(!i.conflicts.is_empty());
    }

    #[test]
    fn a_part_without_a_figure_gets_an_implied_one() {
        let i = interpret("long silver hair");
        assert_eq!(i.subjects.len(), 1);
        assert_eq!(i.subjects[0].noun, "character");
        assert!(i.note.contains("implied"));
    }

    #[test]
    fn a_still_life_does_not_invent_a_figure() {
        let i = interpret("a ceramic mug on a wooden desk, close up");
        assert!(
            i.subjects.iter().all(|s| !s.category.is_figure()),
            "subjects: {:?}",
            i.subjects.iter().map(|s| &s.noun).collect::<Vec<_>>()
        );
        assert_eq!(i.subjects.len(), 2, "the mug and the desk are separate objects");
        assert!(i.subjects.iter().all(|s| s.components.is_empty()));
    }

    #[test]
    fn plurals_are_read_as_a_count_on_one_figure() {
        let i = interpret("two characters, wide shot");
        assert_eq!(i.subjects.len(), 1);
        assert_eq!(i.subjects[0].count, 2);
        assert!(i.unplaced.is_empty(), "unplaced: {:?}", i.unplaced);
    }

    #[test]
    fn unknown_words_lower_coverage_rather_than_vanishing() {
        let i = interpret("a girl with an obsidian locket");
        assert_eq!(i.unplaced, vec!["obsidian", "locket"]);
        assert!(i.coverage() < 1.0);
    }
}
