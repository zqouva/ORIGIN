//! The generation benchmark: ten descriptions, invariants, and explicit failure
//! conditions.
//!
//! What this suite measures:
//!   * that every prompt produces a structure with the parts its grammar claims,
//!   * that construction is appearance-independent and deterministic,
//!   * that refinement never accepts a frame that still holds a hard violation,
//!   * that the measurements are in the range the evaluators call acceptable,
//!   * wall-clock cost per frame.
//!
//! What it does not measure: whether the picture is good. `passed` means "no
//! evaluator found a hard violation", not "this is a convincing anime girl".
//! A benchmark that scored taste would need human ratings, and pretending a
//! number is taste is exactly the failure this suite is written to avoid.
//!
//! Failure conditions, spelled out:
//!   F1  a prompt yields a structure with no mass parts            -> hard fail
//!   F2  two runs of the same prompt differ in any byte             -> hard fail
//!   F3  changing the palette or style words changes the structure  -> hard fail
//!   F4  a detached or unreachable part appears                     -> hard fail
//!   F5  refinement reports `passed` while a hard violation is open -> hard fail
//!   F6  a PNG fails to encode, decode, or has the wrong size       -> hard fail
//!   F7  a frame costs more than the budget below                   -> reported
//!   F8  coverage outside [0.02, 0.80]                              -> reported
//!
//! F7 and F8 are reported rather than asserted: they are quality signals whose
//! thresholds are not yet grounded in enough runs to fail a build over.

use std::fs;
use std::time::Instant;

use origin::synthesis::pipeline::run;
use origin::synthesis::structure::hierarchy::inspect;

const BENCH: &[(&str, &str)] = &[
    (
        "girl",
        "brown-skinned anime girl, long hair in a high ponytail, large red bow, \
         city street at dusk, dynamic pose",
    ),
    ("mug", "a ceramic mug on a wooden table, warm light, close up"),
    ("tree", "a tall tree in a field, wide shot"),
    ("tower", "a tall stone tower on a hill, wide shot"),
    ("cat", "a sleeping cat on a cushion, soft light"),
    ("house", "a small house with a red roof, wide shot"),
    ("vase", "a blue glass vase on a table, close up"),
    ("two_figures", "two girls standing side by side, wide shot"),
    ("field", "an empty field at sunset, wide shot"),
    (
        "portrait",
        "close up portrait of an old man with a beard, warm light",
    ),
];

fn frame(prompt: &str, w: usize, h: usize, look: &serde_json::Value) -> origin::synthesis::pipeline::Frame {
    run(prompt, w, h, look)
}

/// The whole suite, run once. Kept in one test so the report is a single table
/// and the PNGs are written in one place.
#[test]
fn benchmark_runs_and_reports() {
    let dir = std::path::Path::new("../renders/bench");
    let _ = fs::create_dir_all(dir);

    let mut rows: Vec<String> = Vec::new();
    let mut failures: Vec<String> = Vec::new();

    for (name, prompt) in BENCH {
        let started = Instant::now();
        let f = frame(prompt, 640, 480, &serde_json::json!({}));
        let ms = started.elapsed().as_millis();

        let s = &f.rendered.structure;
        let parts = s.parts();
        let masses = parts
            .iter()
            .filter(|p| p.shape.is_some() || !p.children.is_empty())
            .count();

        // F1
        if masses == 0 {
            failures.push(format!("{name}: F1 no built parts"));
        }

        // F4
        let report = inspect(s);
        if !report.detached.is_empty() {
            failures.push(format!("{name}: F4 detached {:?}", report.detached));
        }
        if !report.duplicate_ids.is_empty() {
            failures.push(format!("{name}: F4 duplicate ids {:?}", report.duplicate_ids));
        }

        // F5
        let open_hard: Vec<&str> = f
            .rendered
            .refinement
            .violations
            .iter()
            .filter(|v| v.hard())
            .map(|v| v.id.as_str())
            .collect();
        if f.rendered.refinement.passed && !open_hard.is_empty() {
            failures.push(format!("{name}: F5 passed with {open_hard:?} open"));
        }
        // A hard violation must never survive into a "passed" frame, and every
        // violation must name the evaluator kind that found it.
        for v in &f.rendered.refinement.violations {
            if v.kind.as_str().is_empty() || v.severity <= 0.0 {
                failures.push(format!("{name}: F5 violation {} is unlabelled", v.id));
            }
        }

        // F2: identical prompt, identical bytes.
        let again = frame(prompt, 640, 480, &serde_json::json!({}));
        if again.rendered.painted.rgb != f.rendered.painted.rgb {
            failures.push(format!("{name}: F2 two runs differ"));
        }

        // F3: appearance must not touch structure. A different palette and a
        // different style word list must leave every part id and shape alone.
        let restyled = frame(
            prompt,
            640,
            480,
            &serde_json::json!({"palette": ["#101820", "#f2aa4c"], "style": ["flat"]}),
        );
        let a: Vec<String> = s.parts().iter().map(|p| p.id.clone()).collect();
        let b: Vec<String> = restyled
            .rendered
            .structure
            .parts()
            .iter()
            .map(|p| p.id.clone())
            .collect();
        if a != b {
            failures.push(format!(
                "{name}: F3 structure changed with style ({} vs {} parts)",
                a.len(),
                b.len()
            ));
        }

        // F6
        let png = origin::image::encode_png(&f.rendered.painted.rgb);
        match &png {
            Ok(bytes) => {
                let path = dir.join(format!("{name}.png"));
                let _ = fs::write(&path, bytes);
                match origin::image::decode(bytes) {
                    Ok(rgb) if rgb.w == 640 && rgb.h == 480 => {}
                    Ok(rgb) => failures.push(format!("{name}: F6 decoded {}x{}", rgb.w, rgb.h)),
                    Err(e) => failures.push(format!("{name}: F6 {e}")),
                }
            }
            Err(e) => failures.push(format!("{name}: F6 encode failed: {e}")),
        }

        let cov = f.rendered.painted.coverage;
        let cov_flag = if !(0.02..=0.80).contains(&cov) { " F8" } else { "" };
        let grammars = f
            .rendered
            .grammars
            .iter()
            .map(|(g, n)| format!("{g}({n})"))
            .collect::<Vec<_>>()
            .join("+");
        rows.push(format!(
            "{name:<12} parts {:>3}  {:>7.3}->{:>7.3}  {}  {ms:>5} ms  cov {:.3}{cov_flag}  {}",
            parts.len(),
            f.rendered.refinement.total_start,
            f.rendered.refinement.total_end,
            if f.rendered.refinement.passed { "pass" } else { "open" },
            cov,
            grammars
        ));
    }

    println!("\n=== generation benchmark (640x480, 3 refinement rounds) ===");
    println!("prompt       parts   score start ->  end  state     time       coverage  grammar");
    for r in &rows {
        println!("{r}");
    }
    if failures.is_empty() {
        println!("\ninvariants: F1-F6 hold for all {} prompts", BENCH.len());
    } else {
        println!("\nFAILURES:");
        for f in &failures {
            println!("  {f}");
        }
    }
    assert!(failures.is_empty(), "benchmark failures: {failures:#?}");
}

/// The same prompt at two sizes must agree about structure: resolution is a
/// raster concern, not a construction one.
#[test]
fn resolution_does_not_change_the_structure() {
    let prompt = "a ceramic mug on a wooden table, close up";
    let small = frame(prompt, 320, 240, &serde_json::json!({}));
    let large = frame(prompt, 960, 720, &serde_json::json!({}));
    let a: Vec<String> = small.rendered.structure.parts().iter().map(|p| p.id.clone()).collect();
    let b: Vec<String> = large.rendered.structure.parts().iter().map(|p| p.id.clone()).collect();
    assert_eq!(a, b);
    assert_eq!(
        small.rendered.painted.coverage > 0.0,
        large.rendered.painted.coverage > 0.0
    );
}

/// Adapting a model file never claims execution. A malformed file is rejected
/// with a reason; a plausible one is described, not run.
#[test]
fn adapters_report_and_do_not_execute() {
    let bad = origin::adapters::inspect(b"\x00\x01\x02 not a safetensors file");
    assert!(bad.is_err(), "a malformed file must not be accepted");

    let mut buf: Vec<u8> = Vec::new();
    let header = br#"{"w":{"dtype":"F16","shape":[2,2],"data_offsets":[0,8]}}"#;
    buf.extend_from_slice(&(header.len() as u64).to_le_bytes());
    buf.extend_from_slice(header);
    buf.extend_from_slice(&[0u8; 8]);
    let ok = origin::adapters::inspect(&buf);
    assert!(ok.is_ok(), "a well-formed header should be described: {ok:?}");
    let report = ok.unwrap().to_json();
    // The report describes the file; nothing in it says the file was run.
    assert!(report["tensors"].as_u64().unwrap_or(0) >= 1);
    assert!(report["digest"].is_string());
    assert!(
        report["summary"].as_str().unwrap_or("").contains("tensor(s)"),
        "summary should describe what was found: {}",
        report["summary"]
    );
}
