// ORIGIN server — Rust HTTP framework over a C++ compute core.
//
// Rust owns: process lifecycle, request parsing, base64 transport, JSON
// metrics, body limits, and the embedded client.
// C++ owns: decoding, filtering, segmentation, colour transfer, encoding.
//
// No network egress, no API keys, no model weights.

use axum::{
    extract::{DefaultBodyLimit, Extension},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use std::ffi::{c_char, c_double, c_int, CStr};
use std::time::Instant;

mod aai;
mod datastore;
mod inference;
mod origin_file;
mod prompt;
mod social;
mod trainer;

// ---------------------------------------------------------------- C ABI ----

#[repr(C)]
struct OriginImage {
    data: *mut u8,
    width: c_int,
    height: c_int,
    channels: c_int,
}

#[repr(C)]
struct OriginMetrics {
    psnr: c_double,
    ssim: c_double,
    edge_iou: c_double,
    delta_e: c_double,
    seconds: c_double,
    eigen: [c_double; 3],
    edge_density: c_double,
    sharpness: c_double,
    detail_corr: c_double,
    coherence: c_double,
    width: c_int,
    height: c_int,
    source_width: c_int,
    source_height: c_int,
    palette: c_int,
    threads: c_int,
    method: [c_char; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OriginStyleStats {
    bake_version: c_int,
    chroma_cdf: [f32; 256],
    mean_l: f32,
    std_l: f32,
    mean_hue: f32,
    colourfulness: f32,
    detail_std: f32,
    swatch_count: c_int,
    swatches: [u8; 48],
}

fn to_ffi_stats(s: &origin_file::StyleStats) -> OriginStyleStats {
    OriginStyleStats {
        bake_version: s.bake_version,
        chroma_cdf: s.chroma_cdf,
        mean_l: s.mean_l,
        std_l: s.std_l,
        mean_hue: s.mean_hue,
        colourfulness: s.colourfulness,
        detail_std: s.detail_std,
        swatch_count: s.swatch_count,
        swatches: s.swatches,
    }
}

fn from_ffi_stats(s: &OriginStyleStats) -> origin_file::StyleStats {
    origin_file::StyleStats {
        bake_version: s.bake_version,
        chroma_cdf: s.chroma_cdf,
        mean_l: s.mean_l,
        std_l: s.std_l,
        mean_hue: s.mean_hue,
        colourfulness: s.colourfulness,
        detail_std: s.detail_std,
        swatch_count: s.swatch_count,
        swatches: s.swatches,
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OriginSceneMetrics {
    seconds: f64,
    width: c_int,
    height: c_int,
    objects: c_int,
    lights: c_int,
    frame: c_int,
    frames: c_int,
    method: [c_char; 64],
}

impl Default for OriginSceneMetrics {
    fn default() -> Self {
        OriginSceneMetrics {
            seconds: 0.0,
            width: 0,
            height: 0,
            objects: 0,
            lights: 0,
            frame: 0,
            frames: 0,
            method: [0; 64],
        }
    }
}

extern "C" {
    fn origin_version() -> *const c_char;
    fn origin_generate(
        description: *const c_char,
        width: c_int,
        height: c_int,
        seed: u32,
        frame: c_int,
        frame_count: c_int,
        out: *mut OriginImage,
        metrics: *mut OriginSceneMetrics,
    ) -> c_int;
    fn origin_abi() -> c_int;
    fn origin_last_error() -> *const c_char;
    fn origin_styles(names: *mut *const c_char, max: c_int) -> c_int;
    fn origin_decode(bytes: *const u8, len: usize, out: *mut OriginImage) -> c_int;
    fn origin_encode_png(img: *const OriginImage, out: *mut *mut u8, out_len: *mut usize) -> c_int;
    fn origin_free(img: *mut OriginImage);
    fn origin_free_buffer(p: *mut u8);
    fn origin_stylize(
        src: *const OriginImage,
        reference: *const OriginImage,
        style: *const c_char,
        strength: c_double,
        max_edge: c_int,
        screentone: c_int,
        out: *mut OriginImage,
        metrics: *mut OriginMetrics,
    ) -> c_int;
    fn origin_style_bake(bytes: *const u8, len: usize, out: *mut OriginStyleStats) -> c_int;
    fn origin_stylize_baked(
        src: *const OriginImage,
        style: *const OriginStyleStats,
        strength: c_double,
        max_edge: c_int,
        screentone: c_int,
        out: *mut OriginImage,
        metrics: *mut OriginMetrics,
    ) -> c_int;
    fn origin_expand(
        src: *const OriginImage,
        left: c_int,
        right: c_int,
        top: c_int,
        bottom: c_int,
        patch: c_int,
        overlap: c_int,
        out: *mut OriginImage,
    ) -> c_int;
}

fn api_error() -> String {
    unsafe {
        let p = origin_last_error();
        if p.is_null() {
            "unknown error".into()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

fn engine_version() -> String {
    unsafe {
        let p = origin_version();
        if p.is_null() {
            "unknown".into()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

fn style_names() -> Vec<String> {
    unsafe {
        let total = origin_styles(std::ptr::null_mut(), 0);
        if total <= 0 {
            return Vec::new();
        }
        let mut ptrs: Vec<*const c_char> = vec![std::ptr::null(); total as usize];
        let got = origin_styles(ptrs.as_mut_ptr(), total);
        ptrs.truncate(got.max(0) as usize);
        ptrs.iter()
            .map(|p| {
                if p.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(*p).to_string_lossy().into_owned()
                }
            })
            .collect()
    }
}

// ------------------------------------------------------------- payloads ----

#[derive(Deserialize)]
struct StylizeReq {
    image: String,
    #[serde(default)]
    reference: Option<String>,
    #[serde(default = "default_style")]
    style: String,
    #[serde(default = "default_strength")]
    strength: f64,
    #[serde(default = "default_edge")]
    max_edge: i32,
    #[serde(default)]
    screentone: bool,
    /// A `.origin` style file (base64). When present the render uses the baked
    /// statistics and ignores `style` and `reference`.
    #[serde(default)]
    style_file: Option<String>,
}

fn default_style() -> String {
    "photoreal".into()
}
fn default_strength() -> f64 {
    0.75
}
fn default_edge() -> i32 {
    0 // native computation: no downscale unless the caller asks for one
}

#[derive(Deserialize)]
struct ExpandReq {
    image: String,
    #[serde(default = "d_left")]
    left: i32,
    #[serde(default = "d_right")]
    right: i32,
    #[serde(default = "d_top")]
    top: i32,
    #[serde(default = "d_bottom")]
    bottom: i32,
    #[serde(default = "d_patch")]
    patch: i32,
    #[serde(default = "d_overlap")]
    overlap: i32,
}
fn d_left() -> i32 {
    160
}
fn d_right() -> i32 {
    160
}
fn d_top() -> i32 {
    0
}
fn d_bottom() -> i32 {
    0
}
fn d_patch() -> i32 {
    24
}
fn d_overlap() -> i32 {
    8
}

#[derive(Serialize)]
struct MetricsOut {
    psnr: f64,
    ssim: f64,
    edge_iou: f64,
    delta_e: f64,
    seconds: f64,
    eigen: [f64; 3],
    edge_density: f64,
    sharpness: f64,
    detail_corr: f64,
    coherence: f64,
    width: i32,
    height: i32,
    source_width: i32,
    source_height: i32,
    palette: i32,
    threads: i32,
    method: String,
}

#[derive(Serialize)]
struct OkOut {
    ok: bool,
    png: String,
    metrics: Option<MetricsOut>,
    total_ms: f64,
}

#[derive(Serialize)]
struct ErrOut {
    ok: bool,
    error: String,
}

fn json_err(status: StatusCode, msg: String) -> Response {
    (status, Json(ErrOut { ok: false, error: msg })).into_response()
}

// ------------------------------------------------------------- blocking ----

struct RenderOutcome {
    png: Vec<u8>,
    metrics: Option<OriginMetrics>,
}

fn decode_b64(data: &str) -> Result<Vec<u8>, String> {
    let trimmed = data.trim();
    let payload = match trimmed.find(',') {
        Some(i) if trimmed[..i].contains("base64") => &trimmed[i + 1..],
        _ => trimmed,
    };
    STANDARD
        .decode(payload)
        .map_err(|e| format!("base64 decode failed: {e}"))
}

fn render_blocking(
    image: &[u8],
    reference: Option<&[u8]>,
    style: &str,
    strength: f64,
    max_edge: i32,
    screentone: bool,
) -> Result<RenderOutcome, String> {
    let mut src = OriginImage { data: std::ptr::null_mut(), width: 0, height: 0, channels: 0 };
    let ok = unsafe { origin_decode(image.as_ptr(), image.len(), &mut src) };
    if ok == 0 {
        return Err(api_error());
    }

    let mut refimg = OriginImage {
        data: std::ptr::null_mut(),
        width: 0,
        height: 0,
        channels: 0,
    };
    let has_ref = if let Some(r) = reference {
        let ok = unsafe { origin_decode(r.as_ptr(), r.len(), &mut refimg) };
        if ok == 0 {
            unsafe { origin_free(&mut src) };
            return Err(api_error());
        }
        true
    } else {
        false
    };

    let cstyle = std::ffi::CString::new(style).map_err(|_| "invalid style name".to_string())?;
    let mut out = OriginImage { data: std::ptr::null_mut(), width: 0, height: 0, channels: 0 };
    let mut metrics = OriginMetrics {
        psnr: 0.0,
        ssim: 0.0,
        edge_iou: 0.0,
        delta_e: 0.0,
        seconds: 0.0,
        eigen: [0.0; 3],
        edge_density: 0.0,
        sharpness: 0.0,
        detail_corr: 0.0,
        coherence: 0.0,
        width: 0,
        height: 0,
        source_width: 0,
        source_height: 0,
        palette: 0,
        threads: 0,
        method: [0; 64],
    };

    let ok = unsafe {
        origin_stylize(
            &src,
            if has_ref { &refimg } else { std::ptr::null() },
            cstyle.as_ptr(),
            strength,
            max_edge,
            if screentone { 1 } else { 0 },
            &mut out,
            &mut metrics,
        )
    };

    if has_ref {
        unsafe { origin_free(&mut refimg) };
    }
    unsafe { origin_free(&mut src) };

    if ok == 0 {
        return Err(api_error());
    }

    let mut png_ptr: *mut u8 = std::ptr::null_mut();
    let mut png_len: usize = 0;
    let enc = unsafe { origin_encode_png(&out, &mut png_ptr, &mut png_len) };
    unsafe { origin_free(&mut out) };
    if enc == 0 || png_ptr.is_null() {
        return Err(api_error());
    }
    let png = unsafe { std::slice::from_raw_parts(png_ptr, png_len).to_vec() };
    unsafe { origin_free_buffer(png_ptr) };

    Ok(RenderOutcome { png, metrics: Some(metrics) })
}

fn bake_bytes(image: &[u8]) -> Result<origin_file::StyleStats, String> {
    let mut stats = OriginStyleStats {
        bake_version: 0,
        chroma_cdf: [0.0; 256],
        mean_l: 0.0,
        std_l: 0.0,
        mean_hue: 0.0,
        colourfulness: 0.0,
        detail_std: 0.0,
        swatch_count: 0,
        swatches: [0; 48],
    };
    let ok = unsafe { origin_style_bake(image.as_ptr(), image.len(), &mut stats) };
    if ok == 0 {
        return Err(api_error());
    }
    Ok(from_ffi_stats(&stats))
}

fn render_baked_blocking(
    image: &[u8],
    stats: &origin_file::StyleStats,
    strength: f64,
    max_edge: i32,
) -> Result<RenderOutcome, String> {
    let form = to_ffi_stats(stats);

    let mut src = OriginImage { data: std::ptr::null_mut(), width: 0, height: 0, channels: 0 };
    let ok = unsafe { origin_decode(image.as_ptr(), image.len(), &mut src) };
    if ok == 0 {
        return Err(api_error());
    }

    let mut out = OriginImage { data: std::ptr::null_mut(), width: 0, height: 0, channels: 0 };
    let mut metrics = OriginMetrics {
        psnr: 0.0,
        ssim: 0.0,
        edge_iou: 0.0,
        delta_e: 0.0,
        seconds: 0.0,
        eigen: [0.0; 3],
        edge_density: 0.0,
        sharpness: 0.0,
        detail_corr: 0.0,
        coherence: 0.0,
        width: 0,
        height: 0,
        source_width: 0,
        source_height: 0,
        palette: 0,
        threads: 0,
        method: [0; 64],
    };
    let ok = unsafe { origin_stylize_baked(&src, &form, strength, max_edge, 0, &mut out, &mut metrics) };
    unsafe { origin_free(&mut src) };
    if ok == 0 {
        return Err(api_error());
    }

    let mut png_ptr: *mut u8 = std::ptr::null_mut();
    let mut png_len: usize = 0;
    let enc = unsafe { origin_encode_png(&out, &mut png_ptr, &mut png_len) };
    unsafe { origin_free(&mut out) };
    if enc == 0 || png_ptr.is_null() {
        return Err(api_error());
    }
    let png = unsafe { std::slice::from_raw_parts(png_ptr, png_len).to_vec() };
    unsafe { origin_free_buffer(png_ptr) };
    Ok(RenderOutcome { png, metrics: Some(metrics) })
}

fn metrics_to_json(m: &OriginMetrics) -> MetricsOut {
    let method = unsafe { CStr::from_ptr(m.method.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    MetricsOut {
        psnr: m.psnr,
        ssim: m.ssim,
        edge_iou: m.edge_iou,
        delta_e: m.delta_e,
        seconds: m.seconds,
        eigen: m.eigen,
        edge_density: m.edge_density,
        sharpness: m.sharpness,
        detail_corr: m.detail_corr,
        coherence: m.coherence,
        width: m.width,
        height: m.height,
        source_width: m.source_width,
        source_height: m.source_height,
        palette: m.palette,
        threads: m.threads,
        method,
    }
}

// -------------------------------------------------------------- handlers ---

async fn health() -> impl IntoResponse {
    let styles = style_names();
    let model = inference::endpoint();
    let model_url = model.as_ref().map(|m| m.url.clone());
    Json(serde_json::json!({
        "ok": true,
        "engine": engine_version(),
        "abi": unsafe { origin_abi() },
        "server": env!("CARGO_PKG_VERSION"),
        "framework": "axum 0.7",
        "styles": styles,
        "neural": model.is_some(),
        "model_bytes": 0,
        "inference": model_url,
        "generation": if model.is_some() { "diffusion+procedural-fallback" } else { "procedural" },
        // What the trainer is doing and what it last published. Read from two
        // small JSON files, so this stays cheap enough for a 5-second poll.
        "trainer": trainer::status(),
        "model": trainer::model(),
    }))
}

async fn train_status() -> impl IntoResponse {
    Json(trainer::status())
}

async fn train_control(Json(body): Json<serde_json::Value>) -> Response {
    match body.get("action").and_then(|v| v.as_str()) {
        Some(action) => match trainer::control(action) {
            Ok(status) => Json(status).into_response(),
            Err(e) => json_err(StatusCode::BAD_REQUEST, e),
        },
        None => json_err(
            StatusCode::BAD_REQUEST,
            "body needs {\"action\": \"start\" | \"stop\" | \"stop-now\"}".into(),
        ),
    }
}

async fn stylize(Json(req): Json<StylizeReq>) -> Response {
    let started = Instant::now();
    let image = match decode_b64(&req.image) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
    };
    if image.is_empty() {
        return json_err(StatusCode::BAD_REQUEST, "empty image".into());
    }
    let reference = match req.reference.as_deref() {
        Some(r) if !r.trim().is_empty() => match decode_b64(r) {
            Ok(v) => Some(v),
            Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
        },
        _ => None,
    };

    // A .origin style replaces the built-in name and the reference image.
    let baked = match req.style_file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(f) => {
            let bytes = match decode_b64(f) {
                Ok(v) => v,
                Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
            };
            let file = match origin_file::decode(&bytes) {
                Ok(v) => v,
                Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
            };
            if file.kind != origin_file::Kind::Style {
                return json_err(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    format!(
                        "this file is a {}, not a style — it is an image to view, not one to apply",
                        file.kind.product()
                    ),
                );
            }
            match origin_file::StyleStats::from_payload(&file.payload) {
                Ok(s) => Some(s),
                Err(e) => return json_err(StatusCode::UNPROCESSABLE_ENTITY, e),
            }
        }
        None => None,
    };

    let style = req.style.clone();
    let strength = req.strength;
    // 0 = native. Otherwise clamp to a compute budget; output is always
    // reconstructed to the source resolution by the core.
    let max_edge = if req.max_edge <= 0 {
        0
    } else {
        req.max_edge.clamp(256, 2600)
    };
    let screentone = req.screentone;

    let outcome = tokio::task::spawn_blocking(move || match baked {
        Some(s) => render_baked_blocking(&image, &s, strength, max_edge),
        None => render_blocking(&image, reference.as_deref(), &style, strength, max_edge, screentone),
    })
    .await;

    match outcome {
        Ok(Ok(o)) => {
            let metrics = o.metrics.as_ref().map(metrics_to_json);
            Json(OkOut {
                ok: true,
                png: STANDARD.encode(&o.png),
                metrics,
                total_ms: started.elapsed().as_secs_f64() * 1000.0,
            })
            .into_response()
        }
        Ok(Err(e)) => json_err(StatusCode::UNPROCESSABLE_ENTITY, e),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("task failed: {e}")),
    }
}

async fn expand(Json(req): Json<ExpandReq>) -> Response {
    let image = match decode_b64(&req.image) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
    };
    let (l, r, t, b, p, o) = (req.left, req.right, req.top, req.bottom, req.patch, req.overlap);
    let outcome = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let mut src = OriginImage { data: std::ptr::null_mut(), width: 0, height: 0, channels: 0 };
        if unsafe { origin_decode(image.as_ptr(), image.len(), &mut src) } == 0 {
            return Err(api_error());
        }
        let mut out = OriginImage { data: std::ptr::null_mut(), width: 0, height: 0, channels: 0 };
        let ok = unsafe { origin_expand(&src, l, r, t, b, p, o, &mut out) };
        unsafe { origin_free(&mut src) };
        if ok == 0 {
            return Err(api_error());
        }
        let mut png_ptr: *mut u8 = std::ptr::null_mut();
        let mut png_len: usize = 0;
        let enc = unsafe { origin_encode_png(&out, &mut png_ptr, &mut png_len) };
        unsafe { origin_free(&mut out) };
        if enc == 0 || png_ptr.is_null() {
            return Err(api_error());
        }
        let png = unsafe { std::slice::from_raw_parts(png_ptr, png_len).to_vec() };
        unsafe { origin_free_buffer(png_ptr) };
        Ok(png)
    })
    .await;

    match outcome {
        Ok(Ok(png)) => Json(serde_json::json!({ "ok": true, "png": STANDARD.encode(&png) })).into_response(),
        Ok(Err(e)) => json_err(StatusCode::UNPROCESSABLE_ENTITY, e),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("task failed: {e}")),
    }
}

// -------------------------------------------------------------- generate ----

#[derive(Deserialize)]
struct GenerateReq {
    description: String,
    #[serde(default)]
    look: Option<prompt::Look>,
    #[serde(default)]
    width: i32,
    #[serde(default)]
    height: i32,
    #[serde(default)]
    seed: u32,
    /// `auto` (default), `model` or `procedural`. `auto` uses the trained model
    /// when one is configured and falls back to the renderer when it is not.
    #[serde(default)]
    backend: Option<String>,
}

/// The prompt the diffusion model receives: the compiled scene tokens as words,
/// the quality trigger the adapter was trained with, and the grade the look
/// panel asked for. It is built from the same parse the renderer uses, so a
/// prompt means the same thing on both backends.
fn model_prompt(compiled: &prompt::Compiled, description: &str) -> String {
    use std::collections::HashSet;
    let mut parts: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let trigger = std::env::var("ORIGIN_MODEL_TRIGGER").unwrap_or_else(|_| "origin_style".into());
    if !trigger.trim().is_empty() {
        parts.push(trigger.trim().to_string());
    }
    // The caller's own words first: a booru-trained adapter wants "blue hair"
    // and "smile" as words, not as the two look parameters they compile to.
    for chunk in description.split(',') {
        let word = chunk
            .split(|c| c == ';' || c == '#' || c == '*')
            .next()
            .unwrap_or("")
            .trim();
        if word.is_empty() {
            continue;
        }
        if seen.insert(word.to_lowercase()) {
            parts.push(word.to_string());
        }
    }
    // Then the canonical scene tokens the compiler resolved, which is what makes
    // an indirect prompt ("a hot drink on a table") reach the model at all.
    for (token, weight) in &compiled.tokens {
        if !seen.insert(token.to_lowercase()) {
            continue;
        }
        parts.push(if (*weight - 1.0).abs() > 0.01 {
            format!("({token}:{weight:.2})")
        } else {
            token.clone()
        });
    }
    if compiled.suffix.contains("shade=cel") || compiled.suffix.contains("module=hanami") {
        parts.push("anime coloring, clean lineart, cel shading".into());
    }
    if compiled.suffix.contains("shade=manga") {
        parts.push("monochrome, screentone, ink".into());
    }
    parts.join(", ")
}

#[derive(Deserialize)]
struct AnimateReq {
    description: String,
    #[serde(default)]
    frames: i32,
    #[serde(default)]
    width: i32,
    #[serde(default)]
    height: i32,
    #[serde(default)]
    seed: u32,
}

fn render_frame(
    desc: &str,
    w: i32,
    h: i32,
    seed: u32,
    frame: i32,
    frames: i32,
) -> Result<(Vec<u8>, i32, i32, OriginSceneMetrics), String> {
    let c = std::ffi::CString::new(desc).map_err(|_| "description contains a null byte".to_string())?;
    let mut img = OriginImage { data: std::ptr::null_mut(), width: 0, height: 0, channels: 0 };
    let mut m = OriginSceneMetrics::default();
    let ok = unsafe { origin_generate(c.as_ptr(), w, h, seed, frame, frames, &mut img, &mut m) };
    if ok == 0 {
        return Err(api_error());
    }
    let len = (img.width as usize) * (img.height as usize) * (img.channels as usize);
    let data = unsafe { std::slice::from_raw_parts(img.data, len).to_vec() };
    let (iw, ih) = (img.width, img.height);
    unsafe { origin_free(&mut img) };
    Ok((data, iw, ih, m))
}

fn encode_rgb(data: &[u8], w: i32, h: i32) -> Result<Vec<u8>, String> {
    let img = OriginImage { data: data.as_ptr() as *mut u8, width: w, height: h, channels: 3 };
    let mut ptr: *mut u8 = std::ptr::null_mut();
    let mut len: usize = 0;
    if unsafe { origin_encode_png(&img, &mut ptr, &mut len) } == 0 || ptr.is_null() {
        return Err(api_error());
    }
    let png = unsafe { std::slice::from_raw_parts(ptr, len).to_vec() };
    unsafe { origin_free_buffer(ptr) };
    Ok(png)
}

fn scene_json(m: &OriginSceneMetrics, extra: serde_json::Value) -> serde_json::Value {
    let mut v = serde_json::json!({
        "seconds": m.seconds,
        "width": m.width,
        "height": m.height,
        "objects": m.objects,
        "lights": m.lights,
        "frame": m.frame,
        "frames": m.frames,
        "method": unsafe { CStr::from_ptr(m.method.as_ptr()) }.to_string_lossy(),
    });
    if let (Some(dst), Some(src)) = (v.as_object_mut(), extra.as_object()) {
        for (k, val) in src {
            dst.insert(k.clone(), val.clone());
        }
    }
    v
}

/// Render, measure, correct once, keep the better frame. This is the engine's
/// answer to a post-training rubric: the same picture, scored on the terms the
/// rubric defines, then re-rendered with the numbers that the score says are off.
fn render_scored(
    compiled: &prompt::Compiled,
    w: i32,
    h: i32,
    seed: u32,
) -> Result<(Vec<u8>, i32, i32, OriginSceneMetrics, prompt::Rubric), String> {
    let (rgb, iw, ih, m) = render_frame(&compiled.description, w, h, seed, 0, 1)?;
    let score = prompt::rubric(&rgb, iw, ih);
    Ok((rgb, iw, ih, m, score))
}

async fn generate(
    Extension(store): Extension<std::sync::Arc<social::Store>>,
    headers: axum::http::HeaderMap,
    Json(req): Json<GenerateReq>,
) -> Response {
    let started = Instant::now();
    let mut compiled = prompt::compile(&req.description);
    if let Some(look) = &req.look {
        compiled = compiled.with_look(look);
    }
    let prompt_text = req.description.clone();
    let keywords: Vec<String> = compiled
        .terms
        .iter()
        .filter(|t| t.role != "unknown")
        .map(|t| t.text.clone())
        .collect();
    let (w, h) = (req.width, req.height);
    let seed = req.seed;
    // The report describes the frame that was kept; the worker gets its own copy
    // because a refinement pass rewrites the numbers it renders with.
    let report = compiled.clone();

    // The trained model is the primary path. The procedural renderer further down
    // is the fallback, and every response says which one produced the pixels.
    let mut engine_note: Option<String> = None;
    let wants_model = req
        .backend
        .as_deref()
        .map(|b| !b.eq_ignore_ascii_case("procedural"))
        .unwrap_or(true);
    if wants_model {
        if let Some(ep) = inference::endpoint() {
            let prompt_for_model = model_prompt(&compiled, &req.description);
            let body = serde_json::json!({
                "prompt": prompt_for_model,
                "width": w,
                "height": h,
                "seed": seed,
            })
            .to_string();
            let deadline = std::time::Duration::from_secs(240);
            match tokio::task::spawn_blocking(move || inference::post_json(&ep, &body, deadline))
                .await
            {
                Ok(Ok(text)) => match serde_json::from_str::<serde_json::Value>(&text) {
                    Ok(v) if v["png"].as_str().is_some() => {
                        let b64 = v["png"].as_str().unwrap_or_default().to_string();
                        let meta = v["meta"].clone();
                        let iw = meta["width"].as_i64().unwrap_or(w as i64) as i32;
                        let ih = meta["height"].as_i64().unwrap_or(h as i64) as i32;
                        let render = STANDARD.decode(&b64).ok().and_then(|bytes| {
                            social::save_render(&store, &headers, &bytes, &prompt_text, iw, ih)
                        });
                        return Json(serde_json::json!({
                            "ok": true,
                            "engine": "diffusion",
                            "png": b64,
                            "metrics": meta,
                            "keywords": keywords,
                            "prompt": report,
                            "rubric": serde_json::Value::Null,
                            "passes": 1,
                            "adjusted": [],
                            "render": render,
                            "total_ms": started.elapsed().as_secs_f64() * 1000.0,
                        }))
                        .into_response();
                    }
                    Ok(v) => {
                        engine_note = Some(format!(
                            "model server: {}",
                            v["error"].as_str().unwrap_or("unusable reply")
                        ))
                    }
                    Err(e) => {
                        engine_note = Some(format!("model server reply was not JSON: {e}"))
                    }
                },
                Ok(Err(e)) => engine_note = Some(format!("model server: {e}")),
                Err(e) => engine_note = Some(format!("model task failed: {e}")),
            }
        }
    }

    let out = tokio::task::spawn_blocking(move || -> Result<(Vec<u8>, i32, i32, OriginSceneMetrics, prompt::Rubric, Vec<String>, u32), String> {
        let (mut rgb, mut iw, mut ih, mut m, mut score) = render_scored(&compiled, w, h, seed)?;
        let mut adjusted: Vec<String> = Vec::new();
        let mut passes = 1u32;
        if score.total < 0.72 {
            let p = &mut compiled.params;
            // Only ever move closer. Fill is unreliable when a floor or wall
            // covers the frame, and widening a composition is the user's choice,
            // not a correction a statistic should make.
            if score.fill < 0.30 {
                p.shot = (p.shot + 0.55).min(1.0);
                adjusted.push("moved closer: the subject filled too little of the frame".into());
            }
            if score.spread < 0.14 {
                p.contrast = (p.contrast * 1.16).min(1.45);
                adjusted.push(format!("contrast {:.2}", p.contrast));
            }
            // Lift a little, not a lot. Multiplying exposure by 1.18 turned a
            // dark frame into grey fog: it lifted the backdrop and the floor as
            // much as the subject. Contrast does the work instead.
            if score.mean < 0.26 {
                p.exposure = (p.exposure * 1.07).min(1.40);
                adjusted.push(format!("exposure {:.2}", p.exposure));
            } else if score.mean > 0.74 {
                p.exposure = (p.exposure * 0.88).max(0.60);
                adjusted.push(format!("exposure {:.2}", p.exposure));
            }
            if score.edge < 0.42 {
                p.detail = (p.detail + 0.18).min(1.70);
                adjusted.push(format!("detail {:.2}", p.detail));
            }
            if !adjusted.is_empty() {
                compiled.description = compiled.rebuild();
                if let Ok((rgb2, iw2, ih2, m2, score2)) = render_scored(&compiled, w, h, seed) {
                    passes = 2;
                    // Keep the better frame. A correction that loses is discarded,
                    // and the report says so.
                    if score2.total > score.total {
                        rgb = rgb2;
                        iw = iw2;
                        ih = ih2;
                        m = m2;
                        score = score2;
                    } else {
                        adjusted.push("correction rejected: the first frame scored higher".into());
                    }
                }
            }
        }
        Ok((rgb, iw, ih, m, score, adjusted, passes))
    })
    .await;

    match out {
        Ok(Ok((rgb, iw, ih, m, score, adjusted, passes))) => match encode_rgb(&rgb, iw, ih) {
            Ok(png) => {
                let render = social::save_render(&store, &headers, &png, &prompt_text, iw, ih);
                Json(serde_json::json!({
                    "ok": true,
                    "engine": "procedural",
                    "engine_note": engine_note,
                    "png": STANDARD.encode(&png),
                    "metrics": scene_json(&m, serde_json::json!({})),
                    "keywords": keywords,
                    "prompt": report,
                    "rubric": score,
                    "passes": passes,
                    "adjusted": adjusted,
                    "render": render,
                    "total_ms": started.elapsed().as_secs_f64() * 1000.0,
                }))
                .into_response()
            }
            Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
        },
        Ok(Err(e)) => json_err(StatusCode::UNPROCESSABLE_ENTITY, e),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("task failed: {e}")),
    }
}

/// Frames are constructed independently from the scene state and laid out as a
/// strip. Nothing is blended: frame 3 is built from its own camera position.
async fn animate(Json(req): Json<AnimateReq>) -> Response {
    let started = Instant::now();
    let desc = req.description.clone();
    let n = req.frames.clamp(2, 8);
    let (w, h) = (req.width, req.height);
    let seed = req.seed;
    let out = tokio::task::spawn_blocking(move || -> Result<(Vec<u8>, i32, i32, Vec<OriginSceneMetrics>), String> {
        let mut frames = Vec::new();
        for f in 0..n {
            frames.push(render_frame(&desc, w, h, seed, f, n)?);
        }
        let (fw, fh) = (frames[0].1, frames[0].2);
        let mut sheet = vec![0u8; (fw as usize) * n as usize * (fh as usize) * 3];
        let sheet_w = fw * n;
        let mut ms = Vec::new();
        for (i, (rgb, _, _, m)) in frames.iter().enumerate() {
            for y in 0..fh as usize {
                let src = (y * fw as usize) * 3;
                let dst = (y * sheet_w as usize + i * fw as usize) * 3;
                sheet[dst..dst + fw as usize * 3].copy_from_slice(&rgb[src..src + fw as usize * 3]);
            }
            ms.push(*m);
        }
        Ok((sheet, sheet_w, fh, ms))
    })
    .await;

    match out {
        Ok(Ok((sheet, sw, sh, ms))) => {
            let total: f64 = ms.iter().map(|m| m.seconds).sum();
            let first = ms.first().copied().unwrap_or_default();
            match encode_rgb(&sheet, sw, sh) {
                Ok(png) => Json(serde_json::json!({
                    "ok": true,
                    "png": STANDARD.encode(&png),
                    "frames": ms.len(),
                    "metrics": scene_json(&first, serde_json::json!({
                        "frame_seconds": total / ms.len().max(1) as f64,
                        "objects": first.objects,
                    })),
                    "total_ms": started.elapsed().as_secs_f64() * 1000.0,
                }))
                .into_response(),
                Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
            }
        }
        Ok(Err(e)) => json_err(StatusCode::UNPROCESSABLE_ENTITY, e),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("task failed: {e}")),
    }
}

// ---------------------------------------------------------------- styles ----

#[derive(Deserialize)]
struct ImportReq {
    file: String,
    #[serde(default)]
    filename: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    license: Option<String>,
    #[serde(default)]
    commercial: bool,
    #[serde(default = "default_true")]
    attribution: bool,
}

fn default_true() -> bool {
    true
}

/// A safetensors file starts with a little-endian JSON length and `{`.
fn looks_like_safetensors(b: &[u8]) -> bool {
    if b.len() < 9 || b[8] != b'{' {
        return false;
    }
    let n = u64::from_le_bytes(b[0..8].try_into().unwrap_or([0; 8])) as usize;
    n > 0 && n < 100 * 1024 * 1024 && 8 + n <= b.len()
}

fn stem(filename: &str) -> String {
    let base = filename.rsplit('/').next().unwrap_or(filename);
    match base.rfind('.') {
        Some(i) if i > 0 => base[..i].to_string(),
        _ => base.to_string(),
    }
}

/// One entry point for "I have a file, make it usable". It says what the file
/// is and does the only thing that file supports:
///
/// * `.origin`   — already ours; described in full, returned unchanged
/// * LoRA / safetensors — the header is read (no tensor data, no execution) and
///   the caller is told that weights cannot become a style; preview images can
/// * anything else — treated as an image and baked into a `.origin` style
async fn import_file(Json(req): Json<ImportReq>) -> Response {
    let bytes = match decode_b64(&req.file) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
    };
    if bytes.is_empty() {
        return json_err(StatusCode::BAD_REQUEST, "empty file".into());
    }

    if origin_file::is_origin(&bytes) {
        return match origin_file::describe(&bytes) {
            Ok(d) => Json(serde_json::json!({
                "ok": true,
                "action": "recognised",
                "file": d,
                "origin": STANDARD.encode(&bytes),
            }))
            .into_response(),
            Err(e) => json_err(StatusCode::BAD_REQUEST, e),
        };
    }

    if looks_like_safetensors(&bytes) {
        return match origin_file::read_safetensors(&bytes) {
            Ok(info) => Json(serde_json::json!({
                "ok": true,
                "action": "lora",
                "needs_preview": true,
                "lora": info,
                "notice": "LoRA weights are numbers for a diffusion model's own layers. ORIGIN has no such layers, so the weights cannot become a style. Its preview images can: they carry the palette, contrast and line character this engine transfers. Import a preview and it bakes instantly.",
            }))
            .into_response(),
            Err(e) => json_err(StatusCode::UNPROCESSABLE_ENTITY, e),
        };
    }

    let name = req
        .name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            let s = stem(&req.filename);
            if s.is_empty() { "imported style".to_string() } else { s }
        });

    let baked = tokio::task::spawn_blocking(move || bake_bytes(&bytes)).await;
    let stats = match baked {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            return json_err(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("could not read that as an image: {e}"),
            )
        }
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("task failed: {e}")),
    };

    let manifest = origin_file::Manifest {
        name,
        author: req.author.clone(),
        created: Some(now_iso8601()),
        license: req.license.clone(),
        attribution: req.attribution,
        commercial: req.commercial,
        engine: Some(engine_version()),
        abi: Some(unsafe { origin_abi() }),
        notes: None,
    };
    let payload = stats.to_payload();
    match origin_file::encode(origin_file::Kind::Style, &manifest, &payload) {
        Ok(file) => Json(serde_json::json!({
            "ok": true,
            "action": "baked",
            "origin": STANDARD.encode(&file),
            "bytes": file.len(),
            "manifest": manifest,
            "style": stats.summary(),
        }))
        .into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

// ------------------------------------------------------------- datastore ----

#[derive(Deserialize)]
struct RememberReq {
    kind: String,
    body: serde_json::Value,
    #[serde(default)]
    id: Option<String>,
}

async fn aai_remember(
    Extension(ds): Extension<std::sync::Arc<datastore::Datastore>>,
    Json(req): Json<RememberReq>,
) -> Response {
    let kind = req.kind.trim().to_string();
    if !matches!(
        kind.as_str(),
        "program" | "quotient" | "experiment" | "note" | "style"
    ) {
        return json_err(
            StatusCode::BAD_REQUEST,
            "kind must be program, quotient, experiment, note or style".into(),
        );
    }
    match ds.append(&kind, req.id, req.body) {
        Ok(rec) => Json(serde_json::json!({
            "ok": true,
            "id": rec.id,
            "created": rec.created,
            "durable": true,
        }))
        .into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn aai_library(
    Extension(ds): Extension<std::sync::Arc<datastore::Datastore>>,
) -> impl IntoResponse {
    Json(serde_json::json!({
        "ok": true,
        "records": ds.list(None),
        "store": ds.stats(),
    }))
}

async fn aai_record(
    Extension(ds): Extension<std::sync::Arc<datastore::Datastore>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    match ds.get(&id) {
        Some(r) => Json(serde_json::json!({ "ok": true, "record": r })).into_response(),
        None => json_err(StatusCode::NOT_FOUND, "no such record".into()),
    }
}

async fn aai_export(
    Extension(ds): Extension<std::sync::Arc<datastore::Datastore>>,
) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], ds.export())
}

#[derive(Deserialize)]
struct ImportStoreReq {
    text: String,
}

async fn aai_import(
    Extension(ds): Extension<std::sync::Arc<datastore::Datastore>>,
    Json(req): Json<ImportStoreReq>,
) -> Response {
    match ds.import(&req.text) {
        Ok((added, rejected)) => Json(serde_json::json!({
            "ok": true,
            "added": added,
            "rejected": rejected,
            "store": ds.stats(),
        }))
        .into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn aai_compact(
    Extension(ds): Extension<std::sync::Arc<datastore::Datastore>>,
) -> Response {
    match ds.compact() {
        Ok(saved) => Json(serde_json::json!({ "ok": true, "bytes_saved": saved, "store": ds.stats() }))
            .into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

// ------------------------------------------------------------------ feed ----

#[derive(Deserialize)]
struct FeedQuery {
    #[serde(default)]
    cursor: usize,
    #[serde(default)]
    limit: usize,
    #[serde(default)]
    sort: String,
    #[serde(default)]
    author: String,
}

#[derive(Deserialize)]
struct PublishReq {
    name: String,
    #[serde(default)]
    palette: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    note: String,
}

fn is_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

async fn aai_publish(
    Extension(ds): Extension<std::sync::Arc<datastore::Datastore>>,
    Extension(store): Extension<std::sync::Arc<social::Store>>,
    headers: axum::http::HeaderMap,
    Json(req): Json<PublishReq>,
) -> Response {
    // The author is the session's account, never a name the client sends:
    // otherwise anyone could publish into someone else's profile and feed.
    let Some(author) = social::session_name(&store, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in to publish".into());
    };
    let name = req.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 48 {
        return json_err(StatusCode::BAD_REQUEST, "name must be 1–48 characters".into());
    }
    if req.palette.len() < 4 || req.palette.len() > 8 || !req.palette.iter().all(|c| is_hex(c)) {
        return json_err(StatusCode::BAD_REQUEST, "palette needs 4–8 #rrggbb colours".into());
    }
    let tags: Vec<String> = req
        .tags
        .iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty() && t.chars().count() <= 18)
        .take(4)
        .collect();
    let notice_name = name.clone();
    let author_name = author.clone();
    let body = serde_json::json!({
        "name": name,
        "palette": req.palette,
        "tags": tags,
        "note": req.note.chars().take(240).collect::<String>(),
        "author": author,
        "uses": 0,
    });
    let resp = match ds.append("style", None, body) {
        Ok(rec) => Json(serde_json::json!({
            "ok": true,
            "id": rec.id,
            "created": rec.created,
            "durable": true,
        }))
        .into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    if resp.status().is_success() {
        social::notify_followers(&store, &author_name, "style", &notice_name, "#feed");
    }
    resp
}

async fn feed(
    axum::extract::Query(q): axum::extract::Query<FeedQuery>,
    Extension(ds): Extension<std::sync::Arc<datastore::Datastore>>,
    Extension(store): Extension<std::sync::Arc<social::Store>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let limit = q.limit.clamp(1, 40).max(if q.limit == 0 { 12 } else { 1 });
    let following = if q.sort == "following" {
        Some(social::followed_names(&store, &headers))
    } else {
        None
    };
    let mut items: Vec<serde_json::Value> = ds
        .list(Some("style"))
        .into_iter()
        .filter(|r| q.author.is_empty() || r.body["author"].as_str() == Some(q.author.as_str()))
        .filter(|r| match &following {
            Some(names) => r.body["author"]
                .as_str()
                .map(|a| names.iter().any(|n| n.eq_ignore_ascii_case(a)))
                .unwrap_or(false),
            None => true,
        })
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "created": r.created,
                "name": r.body["name"],
                "palette": r.body["palette"],
                "tags": r.body["tags"],
                "note": r.body["note"],
                "author": r.body["author"],
                "uses": r.body["uses"].as_u64().unwrap_or(0),
                "sample": r.body["sample"].as_bool().unwrap_or(false),
            })
        })
        .collect();
    if q.sort == "top" {
        items.sort_by_key(|i| std::cmp::Reverse(i["uses"].as_u64().unwrap_or(0)));
    } else {
        items.sort_by_key(|i| std::cmp::Reverse(i["created"].as_str().unwrap_or("").to_string()));
    }
    let total = items.len();
    let start = q.cursor.min(total);
    let end = (start + limit).min(total);
    let page = items[start..end].to_vec();
    Json(serde_json::json!({
        "ok": true,
        "items": page,
        "total": total,
        "next": if end < total { Some(end) } else { None },
    }))
}

async fn profile(
    Extension(store): Extension<std::sync::Arc<social::Store>>,
    Extension(ds): Extension<std::sync::Arc<datastore::Datastore>>,
    headers: axum::http::HeaderMap,
    axum::extract::Path(name): axum::extract::Path<String>,
) -> Response {
    let Some(mut user) = social::public_profile_for(&store, &name, Some(&headers)) else {
        return json_err(StatusCode::NOT_FOUND, "no such account".into());
    };
    let styles: Vec<serde_json::Value> = ds
        .list(Some("style"))
        .into_iter()
        .filter(|r| {
            r.body["author"]
                .as_str()
                .map(|a| a.eq_ignore_ascii_case(&name))
                .unwrap_or(false)
        })
        .map(|r| serde_json::json!({"id": r.id, "name": r.body["name"], "palette": r.body["palette"]}))
        .collect();
    user["styles"] = serde_json::json!(styles);
    user["style_count"] = serde_json::json!(styles.len());
    Json(serde_json::json!({"ok": true, "profile": user})).into_response()
}

/// Seed the feed with clearly-labelled sample styles so the layout has
/// something honest to show on a fresh install.
fn seed_feed(ds: &datastore::Datastore) {
    if !ds.list(Some("style")).is_empty() {
        return;
    }
    let seeds: [(&str, [&str; 4], [&str; 2]); 9] = [
        ("listening room", ["#1a1b26", "#7aa2f7", "#bb9af7", "#c0caf5"], ["night", "soft"]),
        ("cyan terminal", ["#16161e", "#7dcfff", "#2ac3de", "#9ece6a"], ["cool", "crisp"]),
        ("strawberry parfait", ["#f7768e", "#ff9e64", "#e0af68", "#fff5f7"], ["sweet", "pastel"]),
        ("moss and stone", ["#1b1f2e", "#9ece6a", "#565f89", "#c0caf5"], ["earthy", "muted"]),
        ("paper cutout", ["#f2efe6", "#24283b", "#e0af68", "#7aa2f7"], ["flat", "print"]),
        ("neon rain", ["#0f1017", "#bb9af7", "#7dcfff", "#f7768e"], ["night", "vivid"]),
        ("sunlit desk", ["#ff9e64", "#e0af68", "#fff5e6", "#24283b"], ["warm", "still life"]),
        ("blueprint", ["#1a1b26", "#7aa2f7", "#c0caf5", "#3b4261"], ["technical", "line"]),
        ("tea house", ["#565f89", "#e0af68", "#f2efe6", "#9ece6a"], ["quiet", "warm"]),
    ];
    for (i, (name, palette, tags)) in seeds.iter().enumerate() {
        let body = serde_json::json!({
            "name": name,
            "palette": palette,
            "tags": tags,
            "note": "sample style — published so the feed is not empty",
            "author": "origin",
            "uses": (seeds.len() - i) * 3,
            "sample": true,
        });
        let _ = ds.append("style", None, body);
    }
}

// ----------------------------------------------------------------- lora -----

#[derive(Deserialize)]
struct LoraReq {
    name: String,
    /// base64 of the .safetensors file
    data: String,
}

struct LoraInfo {
    tensors: usize,
    rank: Option<u64>,
    alpha: Option<f64>,
    base_model: Option<String>,
    tags: Vec<String>,
    bytes: usize,
}

/// Read the safetensors header: 8-byte little-endian length, then JSON. This is
/// enough to describe a LoRA honestly (rank, alpha, base model, training tags)
/// without pretending to run it — running it needs the base model's weights and
/// a tensor engine, neither of which this server has.
fn read_lora(bytes: &[u8]) -> Result<LoraInfo, String> {
    if bytes.len() < 16 {
        return Err("file is too small to be safetensors".into());
    }
    let n = u64::from_le_bytes(bytes[..8].try_into().unwrap()) as usize;
    if n == 0 || n > bytes.len().saturating_sub(8) || n > 100 * 1024 * 1024 {
        return Err("safetensors header length is invalid".into());
    }
    let header: serde_json::Value =
        serde_json::from_slice(&bytes[8..8 + n]).map_err(|e| format!("header is not JSON: {e}"))?;
    let meta = &header["__metadata__"];
    let mut tensors = 0usize;
    if let Some(obj) = header.as_object() {
        tensors = obj.keys().filter(|k| k.as_str() != "__metadata__").count();
    }
    if tensors == 0 {
        return Err("no tensors in this file".into());
    }
    let num = |v: &serde_json::Value| v.as_str().and_then(|s| s.parse::<f64>().ok());
    let rank = meta["ss_network_dim"]
        .as_u64()
        .or_else(|| num(&meta["ss_network_dim"]).map(|f| f as u64));
    let alpha = meta["ss_network_alpha"].as_f64().or_else(|| num(&meta["ss_network_alpha"]));
    let base_model = meta["ss_base_model_version"]
        .as_str()
        .or_else(|| meta["modelspec.architecture"].as_str())
        .map(|s| s.to_string());

    // ss_tag_frequency is a JSON *string* of dataset -> {tag: count}.
    let mut tags: Vec<(String, u64)> = Vec::new();
    if let Some(raw) = meta["ss_tag_frequency"].as_str() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) {
            if let Some(datasets) = v.as_object() {
                for (_, counts) in datasets {
                    if let Some(c) = counts.as_object() {
                        for (tag, n) in c {
                            tags.push((tag.clone(), n.as_u64().unwrap_or(0)));
                        }
                    }
                }
            }
        }
    }
    tags.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    Ok(LoraInfo {
        tensors,
        rank,
        alpha,
        base_model,
        tags: tags.into_iter().take(6).map(|(t, _)| t).collect(),
        bytes: bytes.len(),
    })
}

/// Deterministic palette from the file digests, so the card is stable.
fn palette_from_digest(digest: &[u8]) -> Vec<String> {
    let hues = [172u32, 258, 196, 330, 42, 150];
    hues.iter()
        .enumerate()
        .map(|(i, base)| {
            let hue = (base + (digest[i] as u32 * 2)) % 360;
            let sat = 48 + (digest[i + 6] as u32 % 26);
            let lig = if i % 2 == 0 { 30 + digest[i + 12] as u32 % 12 } else { 64 + digest[i + 12] as u32 % 12 };
            hsl_to_hex(hue, sat, lig)
        })
        .collect()
}

fn hsl_to_hex(h: u32, s: u32, l: u32) -> String {
    let h = h as f32 / 360.0;
    let s = s as f32 / 100.0;
    let l = l as f32 / 100.0;
    let f = |n: f32| {
        let k = (n + h * 12.0) % 12.0;
        let a = s * l.min(1.0 - l);
        let v = l - a * (k - 3.0).min(9.0 - k).min(1.0).max(-1.0);
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    format!("#{:02x}{:02x}{:02x}", f(0.0), f(8.0), f(4.0))
}

async fn import_lora(
    Extension(ds): Extension<std::sync::Arc<datastore::Datastore>>,
    Extension(store): Extension<std::sync::Arc<social::Store>>,
    headers: axum::http::HeaderMap,
    Json(req): Json<LoraReq>,
) -> Response {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let Some(author) = social::session_name(&store, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in to import".into());
    };
    let bytes = match STANDARD.decode(req.data.as_bytes()) {
        Ok(b) => b,
        Err(_) => return json_err(StatusCode::BAD_REQUEST, "data is not base64".into()),
    };
    if bytes.len() > 96 * 1024 * 1024 {
        return json_err(StatusCode::PAYLOAD_TOO_LARGE, "keep the file under 96 MB".into());
    }
    let info = match read_lora(&bytes) {
        Ok(i) => i,
        Err(e) => return json_err(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    let digest = social::sha256(&bytes);
    let palette = palette_from_digest(&digest);
    let name = if req.name.trim().is_empty() {
        "imported lora".to_string()
    } else {
        req.name.trim().chars().take(48).collect::<String>()
    };
    let mut tags = info.tags.clone();
    if tags.is_empty() {
        tags.push(if info.rank.is_some_and(|r| r <= 8) { "small-rank" } else { "lora" }.into());
    }
    let body = serde_json::json!({
        "name": name,
        "palette": palette,
        "tags": tags,
        "note": format!(
            "LoRA metadata: {} tensors{}{}. Weights are described, not executed: this engine has no base model to apply them to.",
            info.tensors,
            info.rank.map(|r| format!(", rank {r}")).unwrap_or_default(),
            info.base_model.as_ref().map(|b| format!(", {b}")).unwrap_or_default()
        ),
        "author": author,
        "uses": 0,
        "source": "lora",
        "executes_weights": false,
    });
    match ds.append("style", None, body) {
        Ok(rec) => Json(serde_json::json!({
            "ok": true,
            "id": rec.id,
            "tensors": info.tensors,
            "rank": info.rank,
            "alpha": info.alpha,
            "base_model": info.base_model,
            "tags": tags,
            "palette": palette,
            "bytes": info.bytes,
            "executes_weights": false,
            "note": "indexed and published as a style card; the weights themselves are not run",
        }))
        .into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

// --------------------------------------------------------------- google -----

const GOOGLE_CLIENT_ID: &str =
    "198124295918-t19c1slcub6s747njf6bvd3treqdha12.apps.googleusercontent.com";

#[derive(Deserialize)]
struct GoogleReq {
    credential: String,
}

/// Sign in with Google Identity Services.
///
/// The ID token is decoded and its claims are checked: audience, issuer, expiry
/// and verified email. What this build cannot do is verify the token's
/// **signature**: that needs either an HTTPS client and RSA verification in the
/// server, or a dependency on a crypto crate, and this environment has neither.
///
/// Rather than accept a forgeable credential and quietly hand out sessions, the
/// endpoint refuses unless `ORIGIN_GOOGLE_UNVERIFIED=1` is set, in which case it
/// signs in and marks the account unverified and privileged actions stay closed.
async fn google_signin(
    Extension(store): Extension<std::sync::Arc<social::Store>>,
    Json(req): Json<GoogleReq>,
) -> Response {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    let parts: Vec<&str> = req.credential.split('.').collect();
    if parts.len() != 3 {
        return json_err(StatusCode::BAD_REQUEST, "not a JWT".into());
    }
    let claims: serde_json::Value = match URL_SAFE_NO_PAD
        .decode(parts[1])
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
    {
        Some(v) => v,
        None => return json_err(StatusCode::BAD_REQUEST, "token payload is not JSON".into()),
    };

    let aud_ok = claims["aud"].as_str() == Some(GOOGLE_CLIENT_ID);
    let iss = claims["iss"].as_str().unwrap_or_default();
    let iss_ok = iss == "accounts.google.com" || iss == "https://accounts.google.com";
    let exp = claims["exp"].as_i64().unwrap_or(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let email = claims["email"].as_str().unwrap_or_default().to_string();
    let verified_email = claims["email_verified"].as_bool().unwrap_or(false)
        || claims["email_verified"].as_str() == Some("true");

    if !aud_ok {
        return json_err(StatusCode::UNAUTHORIZED, "token was issued for another client".into());
    }
    if !iss_ok {
        return json_err(StatusCode::UNAUTHORIZED, "token issuer is not Google".into());
    }
    if exp <= now {
        return json_err(StatusCode::UNAUTHORIZED, "token has expired".into());
    }
    if email.is_empty() || !verified_email {
        return json_err(StatusCode::UNAUTHORIZED, "Google account has no verified email".into());
    }

    if std::env::var("ORIGIN_GOOGLE_UNVERIFIED").as_deref() != Ok("1") {
        return json_err(
            StatusCode::NOT_IMPLEMENTED,
            "claims check out, but this build cannot verify the token signature (no TLS client and no crypto dependency available offline). Set ORIGIN_GOOGLE_UNVERIFIED=1 to sign in anyway — the account is then marked unverified and gets no moderator rights.".to_string(),
        );
    }

    let display = email.split('@').next().unwrap_or("google-user").to_string();
    match social::sign_in_external(&store, &display, "google") {
        Ok((token, name)) => {
            let mut res = Json(serde_json::json!({
                "ok": true,
                "name": name,
                "issuer_verified": false,
                "notice": "signed in from an unverified ID token (demo path). Signature verification is required before this grants any privilege.",
            }))
            .into_response();
            if let Ok(v) = header::HeaderValue::from_str(&social::session_cookie(&token)) {
                res.headers_mut().insert(header::SET_COOKIE, v);
            }
            res
        }
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

// ------------------------------------------------------------------ aai ----
//
// The architecture's own surface. These endpoints are the intelligence layer:
// no images, no model, no network.

#[derive(Deserialize)]
struct TraceReq {
    inputs: Vec<u64>,
    outputs: Vec<u64>,
}

#[derive(Deserialize)]
struct QuotientReq {
    traces: Vec<TraceReq>,
    #[serde(default)]
    prefix: Vec<u64>,
    input: u64,
}

async fn aai_quotient(Json(req): Json<QuotientReq>) -> Response {
    if req.traces.is_empty() {
        return json_err(StatusCode::BAD_REQUEST, "give at least one trace".into());
    }
    let traces: Vec<aai::Trace> = req
        .traces
        .iter()
        .map(|t| aai::Trace { inputs: t.inputs.clone(), outputs: t.outputs.clone() })
        .collect();
    let q = aai::learn_quotient(&traces);
    let p = q.predict(&req.prefix, req.input);
    let (known, output, evidence, state) = match p {
        aai::Prediction::Known { output, evidence, state } => (true, Some(output), Some(evidence), Some(state)),
        aai::Prediction::Unknown => (false, None, None, None),
    };
    Json(serde_json::json!({
        "ok": true,
        "prediction": {
            "known": known,
            "output": output,
            "evidence": evidence,
            "state": state,
            "note": if known { "supported by observation" } else { "no evidence for this transition — declined rather than guessed" },
        },
        "states": q.state_count(),
        "observations": q.observations,
        "merged_pairs": q.merged_pairs,
        "conflicts": q.conflicts,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct AcquireReq {
    pairs: Vec<(u64, u64)>,
    #[serde(default = "default_cost")]
    cost: u32,
    /// Additional pairs the search never sees, used to check generalisation.
    #[serde(default)]
    held_out: Vec<(u64, u64)>,
}

fn default_cost() -> u32 {
    4
}

async fn aai_acquire(Json(req): Json<AcquireReq>) -> Response {
    if req.pairs.len() < 2 {
        return json_err(StatusCode::BAD_REQUEST, "give at least two examples".into());
    }
    let reg = aai::registry();
    let examples: Vec<aai::Example> = req
        .pairs
        .iter()
        .map(|(n, out)| aai::Example { inputs: vec![aai::Val::Nat(*n)], output: aai::Val::Nat(*out) })
        .collect();
    let bound = req.cost.clamp(1, 6);
    let acq = aai::acquire(&reg, &examples, &[aai::Ty::Nat], aai::Ty::Nat, bound);

    let mut held = Vec::new();
    if let Some(p) = &acq.program {
        for (n, want) in &req.held_out {
            let got = aai::run_program(&reg, &p.tree, &[aai::Val::Nat(*n)])
                .map(|v| v.show())
                .unwrap_or_else(|| "<ill-typed>".into());
            held.push(serde_json::json!({
                "input": n,
                "got": got,
                "want": want,
                "correct": got == want.to_string(),
            }));
        }
    }

    Json(serde_json::json!({
        "ok": true,
        "program": acq.program.as_ref().map(|p| p.text.clone()),
        "cost": acq.program.as_ref().map(|p| p.cost),
        "candidates": acq.candidates,
        "fits": acq.fits,
        "total": acq.total,
        "held_out": held,
        "note": if acq.program.is_some() {
            "cheapest program that reproduces every example exactly"
        } else {
            "no program within the cost bound reproduced every example; nothing was accepted"
        },
    }))
    .into_response()
}

// -------------------------------------------------------------- composer ----
//
// A prompt composer, not a chatbot. It arranges what the user typed into the
// orders and weights diffusion models respond to, and says which field produced
// each clause. No language model is involved and none is claimed: there is no
// key, no weights and no egress.

#[derive(Deserialize)]
struct ComposeReq {
    #[serde(default)]
    subject: String,
    #[serde(default)]
    shot: String,
    #[serde(default)]
    light: String,
    #[serde(default)]
    palette: String,
    #[serde(default)]
    extra: String,
}

fn field(v: &str) -> String {
    v.trim().trim_end_matches('.').trim().to_string()
}

async fn compose(Json(req): Json<ComposeReq>) -> Response {
    let subject = field(&req.subject);
    let shot = field(&req.shot);
    let light = field(&req.light);
    let palette = field(&req.palette);
    let extra = field(&req.extra);
    if subject.is_empty() && shot.is_empty() && light.is_empty() && palette.is_empty() && extra.is_empty() {
        return json_err(StatusCode::BAD_REQUEST, "fill in at least the subject".into());
    }

    let mut sections = Vec::new();
    if !subject.is_empty() {
        sections.push(serde_json::json!({
            "label": "subject",
            "text": subject,
            "note": "what the picture is of — first, because these tokens carry the most weight",
        }));
    }
    if !shot.is_empty() {
        sections.push(serde_json::json!({
            "label": "shot",
            "text": shot,
            "note": "framing and camera; keep it before style words or the model spends early tokens on them",
        }));
    }
    if !light.is_empty() {
        sections.push(serde_json::json!({
            "label": "light",
            "text": light,
            "note": "lighting reads as a single property; one clause is stronger than three synonyms",
        }));
    }
    if !palette.is_empty() {
        sections.push(serde_json::json!({
            "label": "palette",
            "text": palette,
            "note": "colour direction; naming four or five colours is more reliable than 'vibrant'",
        }));
    }
    if !extra.is_empty() {
        sections.push(serde_json::json!({
            "label": "detail",
            "text": extra,
            "note": "props and finish — last, so it decorates rather than decides",
        }));
    }

    let prose = sections
        .iter()
        .map(|s| s["text"].as_str().unwrap_or_default().trim_end_matches('.').to_string())
        .collect::<Vec<_>>()
        .join(". ")
        + ".";

    let tags = sections
        .iter()
        .map(|s| s["text"].as_str().unwrap_or_default())
        .collect::<Vec<_>>()
        .join(", ")
        .replace(". ", ", ")
        .to_lowercase();

    Json(serde_json::json!({
        "ok": true,
        "prose": prose,
        "tags": tags,
        "negative": "lowres, blurry, watermark, signature, text, extra limbs, jpeg artifacts, oversharpened",
        "sections": sections,
        "note": "Deterministic: every clause here came from a field you filled. Nothing was invented, and the same input always gives the same prompt.",
    }))
    .into_response()
}

fn now_iso8601() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Days since epoch, civil-from-days (Howard Hinnant's algorithm).
    let days = secs / 86400;
    let rem = secs % 86400;
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

// --------------------------------------------------------------- assets ----

const INDEX_HTML: &str = include_str!("../../../web/index.html");
const APP_JS: &str = include_str!("../../../web/app.js");
const APP_CSS: &str = include_str!("../../../web/style.css");

// Optional bundled sample photograph so the page can be tested with one click.
// Decoded and re-encoded through the C++ core, so the browser always receives
// a PNG whatever format the source file was.
const SAMPLE_SRC: &[u8] = include_bytes!("../../../bench/refs/photo-1025.jpg");
static SAMPLE_PNG: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();

fn sample_png() -> Option<&'static [u8]> {
    let png = SAMPLE_PNG.get_or_init(|| {
        let mut img = OriginImage { data: std::ptr::null_mut(), width: 0, height: 0, channels: 0 };
        if unsafe { origin_decode(SAMPLE_SRC.as_ptr(), SAMPLE_SRC.len(), &mut img) } == 0 {
            eprintln!("sample decode failed: {}", api_error());
            return Vec::new();
        }
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut len: usize = 0;
        let ok = unsafe { origin_encode_png(&img, &mut ptr, &mut len) } != 0 && !ptr.is_null();
        unsafe { origin_free(&mut img) };
        if !ok {
            eprintln!("sample encode failed: {}", api_error());
            return Vec::new();
        }
        let out = unsafe { std::slice::from_raw_parts(ptr, len).to_vec() };
        unsafe { origin_free_buffer(ptr) };
        out
    });
    if png.is_empty() {
        None
    } else {
        Some(png)
    }
}

async fn index() -> impl IntoResponse {
    Html(INDEX_HTML)
}

async fn sample() -> Response {
    match tokio::task::spawn_blocking(sample_png).await {
        Ok(Some(bytes)) => ([(header::CONTENT_TYPE, "image/png")], bytes).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

// The client is embedded and rebuilt with the server, so it must not be cached
// heuristically: a stale app.js against a new API is how a deploy looks broken.
async fn app_js() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache, must-revalidate"),
        ],
        APP_JS,
    )
}

async fn app_css() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache, must-revalidate"),
        ],
        APP_CSS,
    )
}

/// Icons are images, served from web/icons. Only plain names are addressable, so
/// the route cannot be walked out of the directory.
async fn icon_asset(axum::extract::Path(name): axum::extract::Path<String>) -> Response {
    let safe = !name.is_empty()
        && name.len() <= 48
        && name.ends_with(".svg")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    if !safe {
        return (StatusCode::BAD_REQUEST, "bad icon name").into_response();
    }
    // The server may be started from the repository root or from server/rust,
    // so resolve against the crate location rather than the current directory.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/icons");
    match std::fs::read(format!("{dir}/{name}")) {
        Ok(bytes) => (
            [
                (axum::http::header::CONTENT_TYPE, "image/svg+xml"),
                (
                    axum::http::header::CACHE_CONTROL,
                    "public, max-age=3600, must-revalidate",
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "no such icon").into_response(),
    }
}

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3003);
    let addr = format!("0.0.0.0:{port}");

    let state_path = std::env::var("ORIGIN_STATE")
        .unwrap_or_else(|_| "state/store.json".to_string());
    let store = match social::Store::open(&state_path) {
        Ok(s) => s,
        Err(e) => panic!("cannot open {state_path}: {e}"),
    };
    let data_dir = std::path::Path::new(&state_path)
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("datastore");
    let datastore = match datastore::Datastore::open(&data_dir) {
        Ok(d) => d,
        Err(e) => panic!("cannot open datastore at {}: {e}", data_dir.display()),
    };

    let app = Router::new()
        .route("/", get(index))
        .route("/app.js", get(app_js))
        .route("/style.css", get(app_css))
        .route("/api/health", get(health))
        .route("/api/train/status", get(train_status))
        .route("/api/train/control", post(train_control))
        .route("/api/stylize", post(stylize))
        .route("/api/expand", post(expand))
        .route("/api/style/import", post(import_file))
        .route("/api/prompt/compose", post(compose))
        .route("/api/aai/quotient", post(aai_quotient))
        .route("/api/aai/acquire", post(aai_acquire))
        .route("/api/aai/remember", post(aai_remember))
        .route("/api/aai/library", get(aai_library))
        .route("/api/aai/library/:id", get(aai_record))
        .route("/api/aai/compact", post(aai_compact))
        .route("/api/aai/publish", post(aai_publish))
        .route("/api/feed", get(feed))
        .route("/api/gallery", get(social::gallery))
        .route("/api/notifications", get(social::notifications))
        .route("/api/notifications/read", post(social::notifications_read))
        .route("/api/notices", post(social::post_update))
        .route("/api/profile/:name", get(profile))
        .route("/api/account/role", post(social::set_role))
        .route("/api/account/theme", post(social::set_theme))
        .route("/api/follow", post(social::follow))
        .route("/api/lora", post(import_lora))
        .route("/api/account/profile", post(social::set_profile))
        .route("/api/account/audio", post(social::upload_audio))
        .route("/api/media/:name", get(social::media))
        .route("/api/aai/export", get(aai_export))
        .route("/api/aai/import", post(aai_import))
        .route("/api/auth/google", post(google_signin))
        .layer(Extension(datastore.clone()))
        .route("/api/generate", post(generate))
        .route("/api/animate", post(animate))
        .route("/api/account/create", post(social::create_account))
        .route("/api/account/login", post(social::login))
        .route("/api/account/logout", post(social::logout))
        .route("/api/account/adult", post(social::set_adult))
        .route("/api/forum", get(social::list_threads).post(social::create_thread))
        .route("/api/forum/reply", post(social::reply))
        .route("/api/forum/:id", get(social::get_thread))
        .route("/api/report", post(social::report))
        .route("/api/moderation/queue", get(social::queue))
        .route("/api/moderation/decide", post(social::decide))
        .route("/api/appeal", post(social::appeal))
        .route("/api/account", get(social::me))
        .layer(Extension(store.clone()))
        .route("/sample.png", get(sample))
        .route("/icons/:name", get(icon_asset))
        .layer(DefaultBodyLimit::max(48 * 1024 * 1024));

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| panic!("bind {addr} failed: {e}"));

    println!("ORIGIN server on http://{addr}");
    println!("  engine : {}", engine_version());
    println!("  abi    : {}", unsafe { origin_abi() });
    println!("  styles : {}", style_names().join(", "));
    println!("  sample : bundled {} bytes", SAMPLE_SRC.len());
    seed_feed(&datastore);
    social::seed_notices(&store);
    println!("  state  : {state_path}");
    let ds_stats = datastore.stats();
    println!(
        "  store  : {} records, {} bytes, {} rejected",
        ds_stats["records"], ds_stats["bytes"], ds_stats["rejected_lines"]
    );

    axum::serve(listener, app).await.expect("server failed");
}
