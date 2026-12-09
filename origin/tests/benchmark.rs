//! The benchmark surface.
//!
//! Ten descriptions through one engine, the numbers the engine produced, and the
//! frames it produced them from. The interesting part is not the pass count: it
//! is that each row says *which* requirements were satisfied, so a frame that
//! looks acceptable while missing a requested ponytail is visible in the table.
//!
//! Failure conditions are assertions: a case that names `must` requirements fails
//! the suite when the engine does not satisfy them. Cases without `must` still
//! assert the structural roles they need, so "the tree is branches and leaves" is
//! checked even though no semantic requirement produces it.

use origin::construct::solve;
use origin::prompt;
use origin::visual_graph;

struct Case {
    name: &'static str,
    prompt: &'static str,
    must: &'static [&'static str],
    roles: &'static [&'static str],
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "girl",
            prompt: "a brown-skinned anime girl, long hair in a high ponytail, large red bow, loose white shirt, a rainy city street at night",
            must: &["entity/char-1", "anatomy/char-1/limbs", "hair/char-1/mass", "hair/char-1/ponytail", "accessory/char-1/bow"],
            roles: &["figure.head", "figure.torso", "garment.shell", "hair.ponytail.a", "bow.lobe"],
        },
        Case {
            name: "girl_loose",
            prompt: "a girl with long loose black hair and a pale complexion, standing on a street",
            must: &["entity/char-1", "anatomy/char-1/head-above"],
            roles: &["figure.head", "hair.back", "hair.bang"],
        },
        Case {
            name: "girl_shirt",
            prompt: "a girl in a loose white shirt on a city street",
            must: &["garment/char-1/covers", "garment/char-1/off-head"],
            roles: &["garment.shell", "garment.sleeve"],
        },
        Case {
            name: "street_night",
            prompt: "a rainy city street at night",
            must: &["weather/rain"],
            roles: &["sky", "road", "rain.streak", "skyline.window"],
        },
        Case {
            name: "street_dry",
            prompt: "a city street at dusk",
            must: &[],
            roles: &["sky", "road", "skyline.window"],
        },
        Case {
            name: "tree",
            prompt: "a leafy tree in a field at dusk",
            must: &[],
            roles: &["tree.branch", "tree.leaf"],
        },
        Case {
            name: "tree_bare",
            prompt: "a bare tree in a field at dusk",
            must: &[],
            roles: &["tree.branch"],
        },
        Case {
            name: "mug",
            prompt: "a ceramic mug on a wooden desk",
            must: &[],
            roles: &["prop.vessel"],
        },
        Case {
            name: "tower",
            prompt: "a tall glass tower at night",
            must: &[],
            roles: &["prop.mass", "prop.window"],
        },
        Case {
            name: "tiger",
            prompt: "a large tiger standing in a field at dusk",
            must: &[],
            roles: &["creature.body", "creature.head", "creature.leg", "creature.marking", "creature.tail"],
        },
        Case {
            name: "robe_girl",
            prompt: "a girl in a black robe with long hair in a ponytail",
            must: &["garment/char-1/covers"],
            roles: &["garment.shell", "garment.sash", "hair.ponytail.a"],
        },
        Case {
            name: "umbrella_girl",
            prompt: "a girl with a translucent umbrella in the rain",
            must: &[],
            roles: &["umbrella.canopy", "umbrella.rib", "figure.head"],
        },
        Case {
            name: "hanami_tiger_girl",
            prompt: "a turquoise-haired character wearing a black ceremonial robe, standing beside a large blue tiger",
            must: &["entity/char-1", "entity/char-2"],
            roles: &["figure.head", "garment.shell", "creature.body", "creature.marking"],
        },
        Case {
            name: "veil_thorns_girl",
            prompt: "portrait of a blue-haired girl wearing a white veil, a crown of thorns, a white rose, and a white dress, dark background",
            must: &["entity/char-1"],
            roles: &["figure.head", "garment.shell"],
        },
        Case {
            name: "strawberry_cafe_girl",
            prompt: "a girl with short black hair and pink inner highlights, wearing a white maid headdress with a strawberry bow, red polka-dot capelet, holding a strawberry parfait at a cafe table with a pink teapot",
            must: &["entity/char-1"],
            roles: &["figure.head", "garment.shell"],
        },
        Case {
            name: "unknown",
            prompt: "a hypercube on a street",
            must: &[],
            roles: &["sky"],
        },
    ]
}

#[test]
fn the_benchmark_suite() {
    let dir = std::path::Path::new("../renders/bench");
    std::fs::create_dir_all(dir).ok();
    let mut table = vec![format!(
        "{:<12} {:>8} {:>5} {:>6} {:>7}  {}",
        "case", "surfaces", "reqs", "met", "ms", "unmet"
    )];
    let mut total_reqs = 0usize;
    let mut total_hit = 0usize;

    for case in cases() {
        let intent = prompt::interpret(case.prompt);
        let graph = visual_graph::build(&intent);
        let p = solve::draw(&intent, &graph, 640, 480, 3);

        if let Ok(png) = origin::image::encode_png(&p.to_rgb()) {
            std::fs::write(dir.join(format!("{}.png", case.name)), png).ok();
        }
        for role in case.roles {
            assert!(
                p.scene.role_count(role) > 0,
                "{}: the construction has no '{}' surfaces",
                case.name,
                role
            );
        }
        for need in case.must {
            assert!(
                p.evaluation
                    .requirements
                    .iter()
                    .any(|r| r.satisfied && r.id.contains(need)),
                "{}: requirement '{}' was not satisfied; unmet: {:?}",
                case.name,
                need,
                p.evaluation.failures
            );
        }
        if case.name == "street_dry" {
            assert_eq!(
                p.scene.role_count("rain.streak"),
                0,
                "rain appeared without being described"
            );
        }
        total_reqs += p.evaluation.total;
        total_hit += p.evaluation.satisfied;
        let unmet: Vec<&str> = p
            .evaluation
            .requirements
            .iter()
            .filter(|r| !r.satisfied)
            .map(|r| r.id.as_str())
            .collect();
        table.push(format!(
            "{:<12} {:>8} {:>5} {:>6} {:>7}  {}",
            case.name,
            p.scene.surfaces.len(),
            p.evaluation.total,
            p.evaluation.satisfied,
            p.elapsed_ms,
            unmet.join(", ")
        ));
    }
    eprintln!("\n{}\n", table.join("\n"));
    assert!(
        total_hit as f32 / (total_reqs.max(1) as f32) > 0.80,
        "the suite satisfies only {total_hit}/{total_reqs} requirements"
    );
}
