//! The route surface.
//!
//! The interface in `web/` is the contract: every path below is one the UI
//! already calls, and the JSON shapes are the ones it already reads. Where the
//! substrate cannot honestly answer, the route says so with a status and a
//! reason instead of a plausible-looking body.

use std::sync::Arc;

use serde_json::{json, Value};

use crate::l0::index::Index;
use crate::l0::search::{self, Spec};
use crate::l0::term::{Prim, Term, Ty};
use crate::l0::trace::{Provenance, Trace};
use crate::net::http::{Request, Response};
use crate::state::{safe_join, Account, App};
use crate::util::b64;
use crate::util::sha256::digest_hex;
use crate::util::time::{now_iso, now_ms, now_secs};

const STYLE_MAGIC: &str = "ORIGIN-STYLE/1";

pub fn handle(app: &Arc<App>, req: &Request) -> Response {
    let path = req.path.as_str();
    let parts: Vec<&str> = path.trim_matches('/').split('/').filter(|s| !s.is_empty()).collect();

    if req.method == "GET" || req.method == "HEAD" {
        if let Some(res) = static_file(app, path) {
            return res;
        }
    }

    match (req.method.as_str(), parts.as_slice()) {
        ("GET", ["api", "health"]) => health(app),
        ("GET", ["api", "train", "status"]) => Response::ok(app.train_status()),
        ("POST", ["api", "train", "control"]) => {
            let action = req
                .json()
                .and_then(|j| j["action"].as_str().map(|s| s.to_string()))
                .unwrap_or_default();
            match app.train_control(&action) {
                Ok(v) => Response::ok(v),
                Err(e) => Response::err(400, e),
            }
        }
        ("POST", ["api", "stylize"]) => stylize(app, req),
        ("POST", ["api", "expand"]) => expand(req),
        ("POST", ["api", "style", "import"]) => style_import(req),
        ("POST", ["api", "prompt", "compose"]) => {
            let j = req.json().unwrap_or_else(|| json!({}));
            let s = |k: &str| j[k].as_str().unwrap_or("").to_string();
            Response::ok(crate::l4::compose(
                &s("subject"),
                &s("shot"),
                &s("light"),
                &s("palette"),
                &s("extra"),
            ))
        }
        ("POST", ["api", "generate"]) => generate(app, req),
        ("POST", ["api", "intent"]) => intent(req),
        ("GET", ["api", "knowledge"]) => knowledge_route(app),
        ("POST", ["api", "animate"]) => Response::err(
            501,
            "animation is not part of generation 0; the renderer composes still frames only",
        ),
        ("POST", ["api", "lora"]) => lora(req),

        ("GET", ["api", "feed"]) => feed(app, req),
        ("GET", ["api", "gallery"]) => gallery(app, req),
        ("GET", ["api", "notifications"]) => notifications(app, req),
        ("POST", ["api", "notifications", "read"]) => notifications_read(app, req),
        ("POST", ["api", "notices"]) => post_notice(app, req),
        ("GET", ["api", "profile", name]) => profile(app, req, name),
        ("POST", ["api", "follow"]) => follow(app, req),

        ("POST", ["api", "account", "create"]) => account_create(app, req),
        ("POST", ["api", "account", "login"]) => account_login(app, req),
        ("POST", ["api", "account", "logout"]) => account_logout(app, req),
        ("POST", ["api", "account", "adult"]) => account_adult(app, req),
        ("POST", ["api", "account", "profile"]) => account_profile(app, req),
        ("POST", ["api", "account", "audio"]) => account_audio(app, req),
        ("POST", ["api", "account", "theme"]) => account_theme(app, req),
        ("POST", ["api", "account", "role"]) => account_role(app, req),
        ("GET", ["api", "account"]) => account_me(app, req),
        ("POST", ["api", "auth", "google"]) => Response::err(
            501,
            "Google sign-in needs credential verification against Google's keys; this build performs no network verification and refuses rather than trust an unverified token",
        ),

        ("GET", ["api", "forum"]) => forum_list(app),
        ("POST", ["api", "forum"]) => forum_post(app, req),
        ("POST", ["api", "forum", "reply"]) => forum_reply(app, req),
        ("GET", ["api", "forum", id]) => forum_thread(app, id),

        ("POST", ["api", "report"]) => report(app, req),
        ("GET", ["api", "moderation", "queue"]) => moderation_queue(app, req),
        ("POST", ["api", "moderation", "decide"]) => moderation_decide(app, req),
        ("POST", ["api", "appeal"]) => appeal(app, req),

        ("GET", ["api", "media", name]) => media(app, name),

        ("POST", ["api", "aai", "quotient"]) => quotient(req),
        ("POST", ["api", "aai", "acquire"]) => acquire(req),
        ("POST", ["api", "aai", "remember"]) => aai_remember(app, req),
        ("GET", ["api", "aai", "library"]) => aai_library(app),
        ("GET", ["api", "aai", "library", id]) => aai_record(app, id),
        ("POST", ["api", "aai", "compact"]) => aai_compact(app),
        ("POST", ["api", "aai", "publish"]) => aai_publish(app, req),
        ("GET", ["api", "aai", "export"]) => aai_export(app),
        ("POST", ["api", "aai", "import"]) => aai_import(app, req),
        ("POST", ["api", "ground"]) | ("GET", ["api", "ground"]) => ground(app, req),

        _ => Response::err(404, format!("no route for {} {}", req.method, path)),
    }
}

// ------------------------------------------------------------------ health --

fn health(app: &Arc<App>) -> Response {
    let ledger = app.knowledge.lock().unwrap();
    let store = app.synthesis_knowledge.lock().unwrap();
    let stats = store.stats();
    Response::ok(json!({
        "ok": true,
        "engine": format!("ORIGIN construct · {}", crate::VERSION),
        "abi": "construct/2",
        "styles": crate::render::STYLES,
        "uptime_seconds": now_secs().saturating_sub(app.started_at),
        "started": app.started,
        "substrate": crate::l0::manifest(),
        "pipeline": {
            "stages": ["prompt", "visual_graph", "solve", "render", "evaluate", "revise"],
            "renderer": "origin.construct/2",
            "neural_weights": false,
            "three_d": false,
            "abstractions": [
                "figure.anatomy/1", "hair.mass/1", "hair.strand/1", "cloth.shell/1",
                "street.perspective/1", "weather.rain/1", "tree.rewrite/1",
                "prop.vessel/1", "massing.block/1"
            ]
        },
        "knowledge": {
            "attempts": stats.attempts,
            "keys": stats.keys,
            "active": stats.active,
            "versions": stats.versions,
            "corrupt": stats.corrupt
        },
        "evidence": {
            "records": ledger.ledger().records().len(),
            "verified": ledger.ledger().verify().is_ok(),
            "torn_tail": ledger.ledger().was_torn()
        },
        "notes": [
            "no pretrained weights, no 3-D scene, no per-noun templates",
            "images are constructed: abstractions and ports, cubic contours, raster",
            "quality is a list of measured requirements; there is no single verdict score"
        ]
    }))
}

// --------------------------------------------------------------- the frames --

fn decode_field(v: Option<&Value>) -> Result<crate::image::Rgb, Response> {
    let Some(s) = v.and_then(|v| v.as_str()) else {
        return Err(Response::err(400, "missing image data"));
    };
    let bytes = b64::decode(s).map_err(|e| Response::err(400, e))?;
    crate::image::decode(&bytes).map_err(|e| Response::err(422, e))
}

/// A baked style is a small JSON document holding the reference pixels the
/// statistics were taken from. Nothing executable, nothing binary-format.
fn parse_style(raw: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(raw).ok()?;
    let body = text.strip_prefix(STYLE_MAGIC)?.trim_start_matches('\n');
    serde_json::from_str::<Value>(body).ok()
}

fn style_reference(raw: &[u8]) -> Option<crate::image::Rgb> {
    let v = parse_style(raw)?;
    let b = v["reference"].as_str()?;
    let bytes = b64::decode(b).ok()?;
    crate::image::decode(&bytes).ok()
}

fn stylize(_app: &Arc<App>, req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let src = match decode_field(j.get("image")) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let style = j["style"].as_str().unwrap_or("photoreal").to_string();
    let strength = j["strength"].as_f64().unwrap_or(0.8) as f32;
    let max_edge = j["max_edge"].as_u64().unwrap_or(0) as usize;
    let work = src.fit(if max_edge == 0 { 1400 } else { max_edge });

    let mut reference: Option<crate::image::Rgb> = None;
    if let Some(r) = j.get("reference").and_then(|v| v.as_str()) {
        if let Ok(bytes) = b64::decode(r) {
            if let Ok(img) = crate::image::decode(&bytes) {
                reference = Some(img);
            }
        }
    }
    if let Some(sf) = j.get("style_file").and_then(|v| v.as_str()) {
        if let Ok(bytes) = b64::decode(sf) {
            if let Some(img) = style_reference(&bytes) {
                reference = Some(img);
            }
        }
    }

    let t0 = now_ms();
    let out = match crate::render::stylize(&work, &style, strength, reference.as_ref()) {
        Ok(v) => v,
        Err(e) => return Response::err(422, e),
    };
    let seconds = (now_ms() - t0) as f32 / 1000.0;
    let metrics = crate::image::measure(&out, &src, reference.as_ref(), seconds);
    match crate::image::encode_png(&out) {
        Ok(png) => Response::ok(json!({
            "ok": true,
            "png": b64::encode(&png),
            "metrics": metrics,
        })),
        Err(e) => Response::err(500, e),
    }
}

fn expand(req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let src = match decode_field(j.get("image")) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let side = |k: &str| j[k].as_u64().unwrap_or(0).min(1024) as usize;
    let (l, r, t, b) = (side("left"), side("right"), side("top"), side("bottom"));
    let overlap = j["overlap"].as_u64().unwrap_or(8) as usize;
    let t0 = now_ms();
    let out = crate::render::expand(&src, l, r, t, b, overlap);
    let seconds = (now_ms() - t0) as f32 / 1000.0;
    let metrics = crate::image::measure(&out, &src, None, seconds);
    match crate::image::encode_png(&out) {
        Ok(png) => Response::ok(json!({ "ok": true, "png": b64::encode(&png), "metrics": metrics })),
        Err(e) => Response::err(500, e),
    }
}

fn generate(app: &Arc<App>, req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let description = j["description"].as_str().unwrap_or("").trim().to_string();
    if description.is_empty() {
        return Response::err(400, "a description is required");
    }
    if description.len() > 400 {
        return Response::err(400, "descriptions are limited to 400 characters");
    }
    let w = j["width"].as_u64().unwrap_or(640).clamp(128, 2048) as usize;
    let h = j["height"].as_u64().unwrap_or(480).clamp(128, 2048) as usize;
    let seed = j["seed"].as_u64().unwrap_or(1);
    let look = j.get("look").cloned().unwrap_or_else(|| json!({}));
    let rounds = j["rounds"].as_u64().unwrap_or(3).clamp(0, 4) as usize;

    let _ = &look;
    let started = now_ms();
    let intent = crate::prompt::interpret(&description);
    let graph = crate::visual_graph::build(&intent);
    let key = crate::knowledge::feature_key(&intent);
    let digest = digest_hex(description.as_bytes());

    let painting = crate::construct::solve::draw(&intent, &graph, w, h, rounds);
    let png = crate::image::encode_png(&painting.to_rgb()).unwrap_or_default();
    let total_ms = (now_ms() - started) as f64;
    let violations = painting.evaluation.failures.clone();

    // The controls the revision loop settled on, as the knobs the store keeps.
    let mut knobs: std::collections::BTreeMap<String, f32> = std::collections::BTreeMap::new();
    let c = &painting.controls;
    for (name, v) in [
        ("hair.length", c.hair_length),
        ("ponytail.length", c.ponytail_length),
        ("bow.scale", c.bow_scale),
        ("arm.lift.r", c.arm_lift_r),
        ("arm.lift.l", c.arm_lift_l),
        ("arm.bend", c.arm_bend),
        ("garment.looseness", c.looseness),
        ("figure.size", c.size),
        ("figure.lean", c.lean),
    ] {
        knobs.insert(name.to_string(), v);
    }
    // Satisfaction per requirement kind. There is no other score.
    let mut scores: std::collections::BTreeMap<String, f32> = std::collections::BTreeMap::new();
    for r in &painting.evaluation.requirements {
        let e = scores.entry(r.kind.to_string()).or_insert(0.0);
        if r.satisfied {
            *e += 1.0;
        }
    }
    let per_kind: Vec<(String, f32)> = scores.iter().map(|(k, v)| (k.clone(), *v)).collect();
    for (kind, hit) in per_kind {
        let total = painting
            .evaluation
            .requirements
            .iter()
            .filter(|r| r.kind == kind)
            .count() as f32;
        scores.insert(kind, hit / total.max(1.0));
    }
    let prior = app.synthesis_knowledge.lock().unwrap().seed(&key).is_some();
    let (recorded, promoted) = {
        let mut store = app.synthesis_knowledge.lock().unwrap();
        let passed = painting.evaluation.failures.is_empty();
        let mut rec = crate::knowledge::AttemptRecord::new(key.clone(), digest.clone());
        rec.knobs = knobs.clone();
        rec.scores = scores.clone();
        rec.total = painting.evaluation.grade();
        rec.accepted = passed;
        rec.violations = violations.clone();
        rec.duration_ms = total_ms as u64;
        rec.generation = 2;
        let recorded = store.record(rec).is_ok();
        let mut promoted = 0u32;
        if passed {
            if let Ok(v) = store.promote_measured(
                &key,
                knobs.clone(),
                scores.clone(),
                painting.evaluation.grade(),
                &format!("prompt:{digest}"),
            ) {
                promoted = v;
            }
        }
        (recorded, promoted)
    };

    let mut out = json!({
        "ok": true,
        "engine": "origin.construct/2",
        "engine_note": "constructed in image space: semantic graph, abstractions and ports, cubic contours, raster; no weights, no 3-D scene, no per-noun templates",
        "png": b64::encode(&png),
        "width": w,
        "height": h,
        "total_ms": total_ms,
        "seed": seed,
        "subject": intent.subjects.first().map(|s| s.noun.clone()).unwrap_or_default(),
        "intent": intent,
        "graph": graph,
        "structure": construct_json(&painting),
        "evaluation": painting.evaluation,
        "refinement": {
            "builds": painting.builds,
            "grade_start": painting.trace.grade_start,
            "grade_end": painting.trace.grade_end,
            "kept": painting.trace.kept,
            "rejected": painting.trace.rejected,
            "stuck_on": painting.trace.stuck_on,
            "steps": painting.trace.steps,
            "passed": painting.evaluation.failures.is_empty(),
        },
        "appearance": {
            "surfaces": painting.scene.surfaces.len(),
            "coverage": painting.raster.coverage,
            "mean_luma": painting.raster.mean_luma(),
        },
        "knowledge": {
            "key": key,
            "seeded_from_store": prior,
            "recorded": recorded,
            "promoted_version": promoted,
        },
        "notes": painting.notes,
    });

    {
        let name = format!(
            "{}.png",
            &digest_hex(format!("{}:{}:{}", description, seed, now_iso()).as_bytes())[..16]
        );
        let _ = app.write_media(&name, &png);
        if let Some(acct) = session(app, req) {
            app.append(
                "image",
                json!({
                    "author": acct.name,
                    "prompt": description,
                    "media": name,
                    "width": w,
                    "height": h,
                    "seed": seed,
                    "engine": "origin.construct/2",
                }),
            );
        }
        if let Some(o) = out.as_object_mut() {
            o.insert("media".into(), json!(name));
        }
    }
    Response::ok(out)
}

/// The construction, in the shape the interface can inspect without re-deriving
/// it: what was built, where the ports landed, and what the loop settled on.
fn construct_json(p: &crate::construct::solve::Painting) -> Value {
    let mut roles: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    let mut groups: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for s in &p.scene.surfaces {
        *roles.entry(s.role.clone()).or_insert(0) += 1;
        groups.insert(s.group.clone());
    }
    json!({
        "surfaces": p.scene.surfaces.len(),
        "roles": roles,
        "groups": groups,
        "ports": p.scene.ports,
        "parts": p.parts,
        "controls": p.controls,
        "notes": p.scene.notes,
        "builds": p.builds,
    })
}

fn knowledge_route(app: &Arc<App>) -> Response {
    let store = app.synthesis_knowledge.lock().unwrap();
    let stats = store.stats();
    Response::ok(json!({
        "ok": true,
        "stats": stats,
        "attempts": store.attempts().len(),
        "experiments": store.experiments().len(),
        "verified": store.verify().is_ok(),
        "path": store.path(),
        "note": "retrieval seeds knobs; only a measured improvement is promoted",
    }))
}

// -------------------------------------------------------------- the intent ---

/// The front half of the image pipeline, inspectable over HTTP.
///
/// Prose in; semantic intent, visual graph, validation and composition plan out.
/// No pixels: this route exists so the architecture's intermediate
/// representations can be read, diffed and tested instead of being asserted in
/// prose. When structure synthesis lands, the same route grows a raster.
fn intent(req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let Some(prompt) = j["prompt"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Response::err(400, "a prompt is required");
    };
    if prompt.len() > 400 {
        return Response::err(400, "prompts are limited to 400 characters");
    }
    let w = j["width"].as_u64().unwrap_or(832).clamp(64, 4096) as usize;
    let h = j["height"].as_u64().unwrap_or(1216).clamp(64, 4096) as usize;

    let started = now_ms();
    let semantic = crate::prompt::interpret(prompt);
    let graph = crate::visual_graph::build(&semantic);
    let validation = crate::visual_graph::validate(&graph);
    // A smaller frame than a generation request: this route is for reading the
    // construction, not for shipping a picture.
    let (w, h) = (w.min(960), h.min(720));
    let painting = crate::construct::solve::draw(&semantic, &graph, w, h, 0);

    Response::ok(json!({
        "ok": true,
        "engine": "origin.construct/2",
        "stage": "construction",
        "stages_built": ["prompt", "visual_graph", "solve", "render", "evaluate"],
        "total_ms": (now_ms() - started) as f64,
        "intent": semantic,
        "graph": graph,
        "validation": validation,
        "structure": construct_json(&painting),
        "evaluation": painting.evaluation,
        "note": "the same construction POST /api/generate runs, without recording an attempt",
    }))
}

// ----------------------------------------------------------------- styles ---

fn style_import(req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let Some(raw) = j["file"].as_str().and_then(|s| b64::decode(s).ok()) else {
        return Response::err(400, "file is not base64");
    };
    let filename = j["filename"].as_str().unwrap_or("style");
    let stem = filename.rsplit('/').next().unwrap_or(filename);
    let stem = stem.rsplit_once('.').map(|(a, _)| a).unwrap_or(stem);

    // 1. Our own baked format.
    if let Some(v) = parse_style(&raw) {
        return Response::ok(json!({
            "ok": true,
            "action": "recognised",
            "origin": b64::encode(&raw),
            "bytes": raw.len(),
            "manifest": v["manifest"].clone(),
            "file": { "kind": "style", "product": "ORIGIN baked style" },
        }));
    }

    // 2. safetensors: inspected by the adapter subsystem, which reports what it
    //    can measure and what it cannot. It is not executed.
    if raw.len() > 9 && raw[0] == b'{' {
        if let Ok(report) = crate::adapters::inspect_json(&raw) {
            return Response::ok(json!({
                "ok": true,
                "action": "lora",
                "lora": {
                    "tensors": report["tensors"].clone(),
                    "rank": report["rank"].clone(),
                    "base_model": report["architecture"]["base_model"].clone(),
                },
                "adapter": report,
            }));
        }
    }

    // 3. An image: bake its palette and tone into a style document.
    match crate::image::decode(&raw) {
        Ok(img) => {
            let small = img.fit(96);
            let reference = crate::image::encode_png(&small).unwrap_or_default();
            let manifest = json!({
                "name": stem,
                "license": "open",
                "commercial": true,
                "attribution": false,
                "kind": "palette+tone",
                "source": "imported image",
            });
            let doc = json!({
                "format": STYLE_MAGIC,
                "manifest": manifest,
                "reference": b64::encode(&reference),
            });
            let text = format!("{STYLE_MAGIC}\n{}", serde_json::to_string(&doc).unwrap_or_default());
            Response::ok(json!({
                "ok": true,
                "action": "recognised",
                "origin": b64::encode(text.as_bytes()),
                "bytes": text.len(),
                "manifest": doc["manifest"].clone(),
                "file": { "kind": "style", "product": "baked from an image" },
            }))
        }
        Err(e) => Response::err(422, format!("{stem}: {e}")),
    }
}

fn lora(req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let name = j["name"].as_str().unwrap_or("lora").to_string();
    let Some(raw) = j["data"].as_str().and_then(|s| b64::decode(s).ok()) else {
        return Response::err(400, "data is not base64");
    };
    match crate::adapters::inspect_json(&raw) {
        Ok(report) => Response::ok(json!({
            "ok": true,
            "name": name,
            "tensors": report["tensors"].clone(),
            "rank": report["rank"].clone(),
            "tags": report["tags"].clone(),
            "adapter": report,
            "note": "inspected and recorded; a LoRA is not executed, and only its measurable properties are imported",
        })),
        Err(e) => Response::err(422, e),
    }
}

// ------------------------------------------------------------------- social --

fn session(app: &Arc<App>, req: &Request) -> Option<Account> {
    let token = req.session()?;
    let name = app.sessions.lock().unwrap().get(&token).cloned()?;
    app.accounts.lock().unwrap().get(&name)
}

fn require(app: &Arc<App>, req: &Request) -> Result<Account, Response> {
    session(app, req).ok_or_else(|| Response::err(401, "sign in first"))
}

fn feed(app: &Arc<App>, req: &Request) -> Response {
    let cursor = req.q_u64("cursor", 0) as usize;
    let limit = req.q_u64("limit", 12).clamp(1, 48) as usize;
    let sort = req.q("sort").unwrap_or("new");
    let mut items: Vec<Value> = Vec::new();
    for s in app.ledger_tail("style", 200) {
        let id = s["id"].as_str().unwrap_or("").to_string();
        items.push(json!({
            "id": id,
            "name": s["name"],
            "author": s["author"],
            "palette": s["palette"],
            "tags": s["tags"],
            "uses": s["uses"].as_u64().unwrap_or(0),
            "sample": false,
        }));
    }
    for img in app.ledger_tail("image", 200) {
        if items.len() >= 400 {
            break;
        }
        items.push(json!({
            "id": img["id"],
            "name": img["prompt"],
            "author": img["author"],
            "palette": [],
            "tags": ["render"],
            "uses": 0,
            "sample": false,
            "media": img["media"],
        }));
    }
    if sort == "old" {
        items.reverse();
    }
    let total = items.len();
    let slice: Vec<Value> = items.into_iter().skip(cursor).take(limit).collect();
    let next = if cursor + slice.len() < total {
        json!(cursor + slice.len())
    } else {
        Value::Null
    };
    Response::ok(json!({ "ok": true, "items": slice, "next": next }))
}

fn gallery(app: &Arc<App>, req: &Request) -> Response {
    let Some(acct) = session(app, req) else {
        return Response::ok(json!({ "ok": true, "items": [] }));
    };
    let items: Vec<Value> = app
        .ledger_tail("image", 500)
        .into_iter()
        .filter(|r| r["author"] == acct.name)
        .map(|r| {
            json!({
                "url": format!("/api/media/{}", r["media"].as_str().unwrap_or("")),
                "prompt": r["prompt"],
                "created": r["at"],
            })
        })
        .collect();
    Response::ok(json!({ "ok": true, "items": items }))
}

fn notifications(app: &Arc<App>, req: &Request) -> Response {
    let Some(acct) = session(app, req) else {
        return Response::ok(json!({ "ok": true, "items": [], "unread": 0 }));
    };
    let mut items: Vec<Value> = Vec::new();
    for n in app.ledger_tail("notice", 100) {
        items.push(json!({
            "kind": "update",
            "title": n["title"],
            "from": n["author"],
            "body": n["body"],
            "created": n["at"],
            "link": "#notices",
            "read": n["seq"].as_u64().unwrap_or(0) <= acct.read_through,
            "seq": n["seq"],
        }));
    }
    for f in app.ledger_tail("follow", 200) {
        if f["target"] != acct.name {
            continue;
        }
        items.push(json!({
            "kind": "follow",
            "title": format!("{} followed you", f["from"].as_str().unwrap_or("someone")),
            "from": f["from"],
            "body": "",
            "created": f["at"],
            "link": "#profile",
            "read": f["seq"].as_u64().unwrap_or(0) <= acct.read_through,
            "seq": f["seq"],
        }));
    }
    for t in app.ledger_tail("thread", 200) {
        items.push(json!({
            "kind": "forum",
            "title": format!("new thread: {}", t["title"].as_str().unwrap_or("")),
            "from": t["author"],
            "body": "",
            "created": t["at"],
            "link": "#community",
            "read": t["seq"].as_u64().unwrap_or(0) <= acct.read_through,
            "seq": t["seq"],
        }));
    }
    items.sort_by_key(|v| std::cmp::Reverse(v["created"].as_str().unwrap_or("").to_string()));
    let unread = items.iter().filter(|i| i["read"] == false).count();
    items.truncate(60);
    Response::ok(json!({ "ok": true, "items": items, "unread": unread }))
}

fn notifications_read(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let max_seq = app
        .knowledge
        .lock()
        .unwrap()
        .ledger()
        .records()
        .last()
        .map(|r| r.seq)
        .unwrap_or(0);
    app.accounts
        .lock()
        .unwrap()
        .update(&acct.name, |a| a.read_through = max_seq);
    Response::ok(json!({ "ok": true, "read_through": max_seq }))
}

fn post_notice(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    if !matches!(acct.role.as_str(), "owner" | "admin") {
        return Response::err(403, "only the owner or an admin can post updates");
    }
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let title = j["title"].as_str().unwrap_or("").trim().to_string();
    if title.is_empty() {
        return Response::err(400, "give the update a title");
    }
    let body = j["body"].as_str().unwrap_or("").to_string();
    let id = app.append(
        "notice",
        json!({ "title": title, "body": body, "author": acct.name }),
    );
    Response::ok(json!({ "ok": true, "id": id }))
}

fn profile(app: &Arc<App>, req: &Request, name: &str) -> Response {
    let name = crate::net::http::percent(name);
    let Some(p) = app.accounts.lock().unwrap().get(&name) else {
        return Response::err(404, format!("no account named \"{name}\""));
    };
    let me = session(app, req);
    let images: Vec<Value> = app
        .ledger_tail("image", 500)
        .into_iter()
        .filter(|r| r["author"] == p.name)
        .map(|r| {
            json!({
                "url": format!("/api/media/{}", r["media"].as_str().unwrap_or("")),
                "prompt": r["prompt"],
                "created": r["at"],
            })
        })
        .collect();
    let styles: Vec<Value> = app
        .ledger_tail("style", 500)
        .into_iter()
        .filter(|r| r["author"] == p.name)
        .collect();
    let threads = app
        .ledger_tail("thread", 500)
        .into_iter()
        .filter(|r| r["author"] == p.name)
        .count();
    let is_following = me
        .as_ref()
        .map(|m| m.following.iter().any(|f| f.eq_ignore_ascii_case(&p.name)))
        .unwrap_or(false);
    Response::ok(json!({
        "ok": true,
        "profile": {
            "name": p.name,
            "role": p.role,
            "created": p.created,
            "following": p.following.len(),
            "followers": p.followers.len(),
            "threads": threads,
            "style_count": styles.len(),
            "withheld": p.withheld,
            "theme": p.theme,
            "css": p.css,
            "audio": p.audio,
            "images": images,
            "styles": styles,
            "is_following": is_following,
        }
    }))
}

fn follow(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let target = j["name"].as_str().unwrap_or("");
    let mut accounts = app.accounts.lock().unwrap();
    match accounts.follow(&acct.name, target) {
        Ok(following) => {
            if following {
                app.append("follow", json!({ "from": acct.name, "target": target }));
            }
            Response::ok(json!({ "ok": true, "following": following }))
        }
        Err(e) => Response::err(400, e),
    }
}

// ---------------------------------------------------------------- accounts --

fn account_create(app: &Arc<App>, req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let name = j["name"].as_str().unwrap_or("");
    let mut accounts = app.accounts.lock().unwrap();
    match accounts.create(name) {
        Ok((acct, key)) => {
            let token = digest_hex(format!("{}:{}:{}", acct.name, key, now_iso()).as_bytes());
            app.sessions.lock().unwrap().insert(token.clone(), acct.name.clone());
            Response::ok(json!({
                "ok": true,
                "name": acct.name,
                "key": key,
                "role": acct.role,
                "notice": "this key is shown once — it is the only way back into the account",
            }))
            .with_cookie(&token, 60 * 60 * 24 * 30)
        }
        Err(e) => Response::err(400, e),
    }
}

fn account_login(app: &Arc<App>, req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let name = j["name"].as_str().unwrap_or("");
    let key = j["key"].as_str().unwrap_or("");
    let accounts = app.accounts.lock().unwrap();
    match accounts.login(name, key) {
        Ok(acct) => {
            let token = digest_hex(format!("{}:{}:{}", acct.name, key, now_iso()).as_bytes());
            app.sessions.lock().unwrap().insert(token.clone(), acct.name.clone());
            Response::ok(json!({ "ok": true, "name": acct.name, "role": acct.role }))
                .with_cookie(&token, 60 * 60 * 24 * 30)
        }
        Err(e) => Response::err(401, e),
    }
}

fn account_logout(app: &Arc<App>, req: &Request) -> Response {
    if let Some(token) = req.session() {
        app.sessions.lock().unwrap().remove(&token);
    }
    Response::ok(json!({ "ok": true })).with_cookie("", 0)
}

fn account_me(app: &Arc<App>, req: &Request) -> Response {
    match session(app, req) {
        Some(a) => Response::ok(json!({
            "ok": true,
            "signed_in": true,
            "name": a.name,
            "role": a.role,
            "moderator": matches!(a.role.as_str(), "owner" | "admin"),
            "adult": a.adult,
            "withheld": a.withheld,
            "following": a.following,
            "followers": a.followers,
        })),
        None => Response::ok(json!({
            "ok": true,
            "signed_in": false,
            "name": "",
            "role": "guest",
            "moderator": false,
            "adult": false,
            "withheld": false,
        })),
    }
}

fn account_adult(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let want = req.json().and_then(|j| j["adult"].as_bool()).unwrap_or(!acct.adult);
    let updated = app.accounts.lock().unwrap().update(&acct.name, |a| a.adult = want);
    Response::ok(json!({ "ok": true, "adult": updated.map(|a| a.adult).unwrap_or(want) }))
}

fn account_profile(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let css = req
        .json()
        .map(|j| j["css"].as_str().unwrap_or("").to_string())
        .unwrap_or_default();
    // The stylesheet is rendered inside the owner's profile card only; stripping
    // what can escape the page is a boundary, not a style preference.
    let cleaned: String = css
        .replace('<', "")
        .replace("</style", "")
        .replace("url(", "")
        .replace("expression(", "");
    if cleaned.len() > 8_000 {
        return Response::err(413, "profile stylesheets are limited to 8 KB");
    }
    let updated = app
        .accounts
        .lock()
        .unwrap()
        .update(&acct.name, |a| a.css = cleaned.clone());
    Response::ok(json!({ "ok": true, "css": updated.map(|a| a.css).unwrap_or(cleaned) }))
}

fn account_audio(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let Some(data) = j["data"].as_str().and_then(|s| b64::decode(s).ok()) else {
        return Response::err(400, "audio is not base64");
    };
    if data.len() > 700 * 1024 {
        return Response::err(413, "audio is limited to 700 KB");
    }
    let name = format!("{}-audio.bin", digest_hex(acct.name.as_bytes())[..12].to_string());
    if let Err(e) = app.write_media(&name, &data) {
        return Response::err(500, e);
    }
    app.accounts
        .lock()
        .unwrap()
        .update(&acct.name, |a| a.audio = Some(name.clone()));
    Response::ok(json!({ "ok": true, "audio": name, "bytes": data.len() }))
}

fn account_theme(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let colour = |k: &str, fallback: &str| -> String {
        let v = j[k].as_str().unwrap_or(fallback);
        if v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit()) {
            v.to_string()
        } else {
            fallback.to_string()
        }
    };
    let (accent, accent2, banner) = (
        colour("accent", "#7aa2f7"),
        colour("accent2", "#bb9af7"),
        colour("banner", "#1b1f2e"),
    );
    app.accounts.lock().unwrap().update(&acct.name, |a| {
        a.theme.accent = accent.clone();
        a.theme.accent2 = accent2.clone();
        a.theme.banner = banner.clone();
    });
    Response::ok(json!({ "ok": true, "theme": { "accent": accent, "accent2": accent2, "banner": banner } }))
}

fn account_role(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    if !matches!(acct.role.as_str(), "owner" | "admin") {
        return Response::err(403, "only the owner or an admin can change roles");
    }
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let name = j["name"].as_str().unwrap_or("");
    let role = j["role"].as_str().unwrap_or("member");
    if !matches!(role, "member" | "admin" | "owner") {
        return Response::err(400, "roles are member, admin or owner");
    }
    if role == "owner" && acct.role != "owner" {
        return Response::err(403, "only the owner can hand over ownership");
    }
    match app.accounts.lock().unwrap().update(name, |a| a.role = role.to_string()) {
        Some(a) => Response::ok(json!({ "ok": true, "name": a.name, "role": a.role })),
        None => Response::err(404, "no such account"),
    }
}

// ------------------------------------------------------------------- forum --

fn forum_list(app: &Arc<App>) -> Response {
    let threads = app.ledger_tail("thread", 200);
    let replies = app.ledger_tail("reply", 1000);
    let rows: Vec<Value> = threads
        .into_iter()
        .map(|t| {
            let id = t["id"].as_str().unwrap_or("").to_string();
            let count = replies.iter().filter(|r| r["thread"] == id).count();
            json!({
                "id": id,
                "title": t["title"],
                "author": t["author"],
                "replies": count,
                "nsfw": t["nsfw"].as_bool().unwrap_or(false),
                "created": t["at"],
            })
        })
        .collect();
    Response::ok(json!({ "ok": true, "threads": rows }))
}

fn forum_post(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    if acct.withheld {
        return Response::err(403, "posting is withheld pending review — you can appeal");
    }
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let title = j["title"].as_str().unwrap_or("").trim().to_string();
    let body = j["body"].as_str().unwrap_or("").trim().to_string();
    if title.len() < 3 {
        return Response::err(400, "give the thread a title");
    }
    if body.is_empty() {
        return Response::err(400, "a thread needs a body");
    }
    let id = app.append(
        "thread",
        json!({
            "title": title,
            "body": body,
            "author": acct.name,
            "nsfw": j["nsfw"].as_bool().unwrap_or(false),
        }),
    );
    Response::ok(json!({ "ok": true, "id": id }))
}

fn forum_reply(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    if acct.withheld {
        return Response::err(403, "posting is withheld pending review");
    }
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let thread = j["id"].as_str().unwrap_or("").to_string();
    let body = j["body"].as_str().unwrap_or("").trim().to_string();
    if body.is_empty() {
        return Response::err(400, "a reply needs a body");
    }
    let exists = app
        .knowledge
        .lock()
        .unwrap()
        .ledger()
        .get(&thread)
        .map(|r| r.kind == "thread")
        .unwrap_or(false);
    if !exists {
        return Response::err(404, "no such thread");
    }
    let id = app.append("reply", json!({ "thread": thread, "body": body, "author": acct.name }));
    Response::ok(json!({ "ok": true, "id": id }))
}

fn forum_thread(app: &Arc<App>, id: &str) -> Response {
    let k = app.knowledge.lock().unwrap();
    let Some(rec) = k.ledger().get(id) else {
        return Response::err(404, "no such thread");
    };
    if rec.kind != "thread" {
        return Response::err(404, "that record is not a thread");
    }
    let replies: Vec<Value> = k
        .ledger()
        .of_kind("reply")
        .into_iter()
        .filter(|r| r.body["thread"].as_str() == Some(id))
        .map(|r| json!({ "id": r.id, "author": r.body["author"], "body": r.body["body"], "at": r.at }))
        .collect();
    Response::ok(json!({
        "ok": true,
        "thread": {
            "id": rec.id,
            "title": rec.body["title"],
            "body": rec.body["body"],
            "author": rec.body["author"],
            "nsfw": rec.body["nsfw"],
            "created": rec.at,
            "replies": replies,
        }
    }))
}

// -------------------------------------------------------------- moderation --

fn report(app: &Arc<App>, req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let target = j["target"].as_str().unwrap_or("").to_string();
    let reason = j["reason"].as_str().unwrap_or("").to_string();
    if target.is_empty() {
        return Response::err(400, "a report needs a target");
    }
    let by = session(app, req).map(|a| a.name).unwrap_or_else(|| "guest".into());
    let id = app.append("report", json!({ "target": target, "reason": reason, "by": by, "state": "open" }));
    Response::ok(json!({ "ok": true, "id": id }))
}

fn moderation_queue(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    if !matches!(acct.role.as_str(), "owner" | "admin") {
        return Response::err(403, "moderators only");
    }
    let items: Vec<Value> = app
        .ledger_tail("report", 200)
        .into_iter()
        .filter(|r| r["state"] == "open")
        .collect();
    Response::ok(json!({ "ok": true, "items": items }))
}

fn moderation_decide(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    if !matches!(acct.role.as_str(), "owner" | "admin") {
        return Response::err(403, "moderators only");
    }
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let target = j["target"].as_str().unwrap_or("");
    let action = j["action"].as_str().unwrap_or("dismiss");
    let withhold = action == "withhold";
    app.accounts
        .lock()
        .unwrap()
        .update(target, |a| a.withheld = withhold);
    app.append(
        "decision",
        json!({ "target": target, "action": action, "by": acct.name, "note": j["note"] }),
    );
    Response::ok(json!({ "ok": true, "target": target, "withheld": withhold }))
}

fn appeal(app: &Arc<App>, req: &Request) -> Response {
    let acct = match require(app, req) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let note = req.json().and_then(|j| j["body"].as_str().map(|s| s.to_string())).unwrap_or_default();
    let id = app.append("appeal", json!({ "by": acct.name, "body": note }));
    Response::ok(json!({ "ok": true, "id": id, "note": "an appeal is a record; a moderator has to read it" }))
}

fn media(app: &Arc<App>, name: &str) -> Response {
    let name = crate::net::http::percent(name);
    let Some(path) = safe_join(&app.root.join("media"), &name) else {
        return Response::err(400, "bad media name");
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return Response::err(404, "no such media");
    };
    let mime = match name.rsplit_once('.').map(|(_, e)| e).unwrap_or("") {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    };
    Response::bytes(200, mime, bytes)
}

// ----------------------------------------------------------------- the aai ---
// The paths are kept because the interface calls them; the machines behind them
// are L1 (vocabulary) and L0 (search). Nothing here is a continuation of the old
// program synthesizer: there is no shared code and no shared state.

fn quotient(req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let traces: Vec<Trace> = j["traces"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|t| serde_json::from_value::<Trace>(t.clone()).ok())
                .collect()
        })
        .unwrap_or_default();
    if traces.is_empty() {
        return Response::err(400, "at least one trace is required");
    }
    let q = crate::l1::quotient(&traces);
    let input = j["input"].as_u64().unwrap_or(0);
    let p = q.predict(input);
    let vocab = crate::l1::Vocabulary::from_quotient(&q);
    Response::ok(json!({
        "ok": true,
        "states": q.states,
        "observations": q.observations,
        "merged_pairs": q.merged_pairs,
        "classes": q.classes,
        "conflicts": q.conflicts,
        "prediction": {
            "known": p.known,
            "output": p.output,
            "evidence": p.evidence,
            "reason": p.reason,
        },
        "vocabulary": vocab.objects,
    }))
}

fn acquire(req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let examples: Vec<(u64, u64)> = j["pairs"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let arr = p.as_array()?;
                    Some((arr.first()?.as_u64()?, arr.get(1)?.as_u64()?))
                })
                .collect()
        })
        .unwrap_or_default();
    if examples.is_empty() {
        return Response::err(400, "pairs are required");
    }
    let budget = j["cost"].as_u64().unwrap_or(7).clamp(1, 11) as u32;
    let spec = Spec {
        budget,
        lits: vec![0, 1, 2],
        probes: vec![0, 1, 2, 3, 4, 5, 7, 9, 13],
        cap: 40_000,
        fuel: 20_000,
    };
    let out = search::induce(&examples, &spec);
    let held: Vec<Value> = j["held_out"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let arr = p.as_array()?;
                    let input = arr.first()?.as_u64()?;
                    // `[[input, expected], ...]`; the expectation is optional.
                    let expected = arr.get(1).and_then(|v| v.as_u64());
                    Some((input, expected))
                })
                .map(|(input, expected)| {
                    let got = out.program.clone().and_then(|p| {
                        crate::l0::eval::eval(&Term::app(p, Term::nat(input)), 100_000)
                            .ok()
                            .and_then(|v| v.as_nat())
                    });
                    json!({
                        "input": input,
                        "got": got,
                        "expected": expected,
                        "correct": expected.map(|e| Some(e) == got).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Response::ok(json!({
        "ok": true,
        "program": out.program.as_ref().map(|p| p.to_string()),
        "cost": out.program.as_ref().map(|p| p.size()),
        "candidates": out.candidates,
        "fits": out.fits,
        "total": out.candidates,
        "states": out.states,
        "observations": out.observations,
        "exhausted": out.exhausted,
        "held_out": held,
        "note": if out.program.is_some() {
            "smallest typed program consistent with every pair, within bound".to_string()
        } else {
            format!("nothing in the space up to size {budget} fits; declined rather than guessing")
        },
    }))
}

fn aai_remember(app: &Arc<App>, req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let kind = j["kind"].as_str().unwrap_or("note").to_string();
    let body = j["body"].clone();
    let by = session(app, req).map(|a| a.name).unwrap_or_else(|| "local".into());
    match app.knowledge.lock().unwrap().remember(&kind, json!({ "body": body, "by": by })) {
        Ok(rec) => Response::ok(json!({ "ok": true, "id": rec.id, "seq": rec.seq })),
        Err(e) => Response::err(500, e.to_string()),
    }
}

fn aai_library(app: &Arc<App>) -> Response {
    let k = app.knowledge.lock().unwrap();
    let l = k.ledger();
    let records: Vec<Value> = l
        .records()
        .iter()
        .rev()
        .take(100)
        .map(|r| json!({ "id": r.id, "kind": r.kind, "at": r.at, "seq": r.seq, "body": r.body }))
        .collect();
    Response::ok(json!({
        "ok": true,
        "records": records,
        "store": {
            "records": l.records().len(),
            "bytes": l.bytes(),
            "rejected_lines": l.rejected_lines(),
            "torn_tail": l.was_torn(),
            "verified": l.verify().is_ok(),
            "trusted_prefix": l.trusted_prefix(),
        }
    }))
}

fn aai_record(app: &Arc<App>, id: &str) -> Response {
    let k = app.knowledge.lock().unwrap();
    match k.ledger().get(id) {
        Some(r) => Response::ok(json!({ "ok": true, "record": r })),
        None => Response::err(404, "no such record"),
    }
}

fn aai_compact(app: &Arc<App>) -> Response {
    let mut k = app.knowledge.lock().unwrap();
    let verified = k.ledger().verify().is_ok();
    let records = k.ledger().records().len();
    let prefix = k.ledger().trusted_prefix();
    if !verified {
        return Response::err(
            409,
            format!("ledger fails verification after record {prefix}; refusing to compact over evidence"),
        );
    }
    let id = k
        .remember("compact", json!({ "records": records, "at": now_iso() }))
        .ok()
        .map(|r| r.id);
    Response::ok(json!({
        "ok": true,
        "id": id,
        "records": records,
        "note": "compaction in generation 0 appends a checkpoint record; it never rewrites history",
    }))
}

fn aai_publish(app: &Arc<App>, req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let name = j["name"].as_str().unwrap_or("untitled").to_string();
    let palette: Vec<String> = j["palette"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    for c in &palette {
        if c.len() != 7 || !c.starts_with('#') || !c[1..].chars().all(|ch| ch.is_ascii_hexdigit()) {
            return Response::err(400, format!("\"{c}\" is not a #rrggbb colour"));
        }
    }
    let author = session(app, req).map(|a| a.name).unwrap_or_else(|| "local".into());
    let id = app.append(
        "style",
        json!({
            "name": name,
            "author": author,
            "palette": palette,
            "tags": j["tags"],
            "note": j["note"],
            "uses": 0,
        }),
    );
    Response::ok(json!({ "ok": true, "id": id, "durable": true }))
}

fn aai_export(app: &Arc<App>) -> Response {
    let k = app.knowledge.lock().unwrap();
    let mut out = String::new();
    for r in k.ledger().records() {
        out.push_str(&serde_json::to_string(r).unwrap_or_default());
        out.push('\n');
    }
    Response::bytes(200, "application/x-ndjson", out.into_bytes())
}

fn aai_import(app: &Arc<App>, req: &Request) -> Response {
    let lines: Vec<String> = match req.json() {
        Some(j) => j["records"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| {
                        v.as_str()
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| serde_json::to_string(v).unwrap_or_default())
                    })
                    .collect()
            })
            .unwrap_or_default(),
        None => String::from_utf8_lossy(&req.body)
            .lines()
            .map(|s| s.to_string())
            .collect(),
    };
    let mut added = 0usize;
    let mut rejected = 0usize;
    let mut knowledge = app.knowledge.lock().unwrap();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(&line) {
            Ok(v) => {
                let kind = v["kind"].as_str().unwrap_or("imported");
                let body = v["body"].clone();
                if knowledge.remember(kind, body).is_ok() {
                    added += 1;
                } else {
                    rejected += 1;
                }
            }
            Err(_) => rejected += 1,
        }
    }
    Response::ok(json!({ "ok": true, "added": added, "rejected": rejected }))
}

fn ground(app: &Arc<App>, req: &Request) -> Response {
    let Some(j) = req.json() else {
        return Response::err(400, "body is not JSON");
    };
    let src = match decode_field(j.get("image")) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let mut encoder = app.encoder.lock().unwrap();
    if encoder.centroids.is_empty() {
        *encoder = crate::g::Encoder::fit(&[src.clone().fit(256)], 8, 6);
    }
    let hist = encoder.histogram(&src, 4000);
    // Observations are recorded as observations, with the encoder named.
    let id = app.append(
        "observation",
        json!({
            "provenance": Provenance::Observed {
                encoder: format!("patch-kmeans-{}", encoder.version),
                version: encoder.version.clone(),
            },
            "histogram": hist.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
            "trained_on": encoder.trained_on,
        }),
    );
    Response::ok(json!({
        "ok": true,
        "encoder": { "version": encoder.version, "classes": encoder.centroids.len(), "trained_on": encoder.trained_on },
        "histogram": hist.iter().map(|(k, v)| json!({"symbol": k, "count": v})).collect::<Vec<_>>(),
        "provenance": "observed(encoder) — not ground truth",
        "record": id,
    }))
}

// ------------------------------------------------------------------ static --

fn static_file(app: &Arc<App>, path: &str) -> Option<Response> {
    if path == "/sample.png" {
        if app.sample_png.is_empty() {
            return Some(Response::err(404, "no sample"));
        }
        return Some(Response::bytes(200, "image/png", app.sample_png.clone()));
    }
    let rel = if path == "/" || path.is_empty() {
        "index.html"
    } else {
        path.trim_start_matches('/')
    };
    let file = safe_join(&app.web, rel)?;
    let bytes = match std::fs::read(&file) {
        Ok(b) => b,
        Err(_) => {
            // SPA fallback for hash routes is unnecessary (the UI uses hashes),
            // so an unknown path is a real 404.
            return None;
        }
    };
    let mime = match rel.rsplit_once('.').map(|(_, e)| e).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "ico" => "image/x-icon",
        "json" => "application/json",
        _ => "application/octet-stream",
    };
    let mut r = Response::bytes(200, mime, bytes);
    r.headers
        .push(("Cache-Control".into(), "public, max-age=60".into()));
    Some(r)
}

/// The substrate's program surface, exposed for the R-tests and for a caller that
/// wants to see what L0 can express without going through search.
pub fn demo_programs() -> Vec<(String, Term)> {
    vec![
        ("identity".into(), Term::lam(Ty::Nat, Term::Var(0))),
        (
            "double".into(),
            Term::lam(Ty::Nat, Term::app(Term::prim(Prim::Double), Term::Var(0))),
        ),
        (
            "2n+1".into(),
            Term::lam(
                Ty::Nat,
                Term::app(
                    Term::prim(Prim::Inc),
                    Term::apps(Term::prim(Prim::Add), [Term::Var(0), Term::Var(0)]),
                ),
            ),
        ),
    ]
}

/// Intern the demo programs; used by `selftest` to show the index working.
pub fn index_demo() -> Index {
    let mut idx = Index::new();
    for (_, t) in demo_programs() {
        idx.intern(t);
    }
    idx
}
