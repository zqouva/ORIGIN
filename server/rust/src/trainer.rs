//! Control surface for the training daemon.
//!
//! The daemon (Python, needs torch) owns the GPU and the weights. This module
//! owns nothing: it reads `train-status.json`, and writes `train-control.json`
//! when a developer presses a button. That is the entire contract, and it means
//! the server never spawns, signals or supervises a training process — a file
//! survives restarts of either side, needs no port, and can be inspected with
//! `cat` when something goes wrong.
//!
//! `running` is deliberately a heuristic rather than a PID check: the status
//! file carries `updated_at`, and a daemon that stopped writing 30 seconds ago
//! is not training, whatever its last message claimed.

use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn pipeline_dir() -> PathBuf {
    std::env::var("ORIGIN_PIPELINE_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("pipeline-data"))
}

fn read_json(relative: &str) -> serde_json::Value {
    let path = pipeline_dir().join(relative);
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or(serde_json::Value::Null),
        Err(_) => serde_json::Value::Null,
    }
}

/// The checkpoint the trainer last published — the file inference reloads from.
pub fn model() -> serde_json::Value {
    read_json("checkpoints/publish.json")
}

pub fn status() -> serde_json::Value {
    let mut status = read_json("train-status.json");
    if status.is_null() {
        // Never hand a null to a client that will index into it.
        status = serde_json::json!({ "state": "not-running" });
    }
    let control = read_json("train-control.json");
    let updated = status["updated_at"].as_f64().unwrap_or(0.0);
    let age = if updated > 0.0 { now() - updated } else { f64::MAX };
    let state = status["state"].as_str().unwrap_or("not-running");
    serde_json::json!({
        "ok": true,
        "state": state,
        "running": age < 30.0 && state != "paused",
        "status_age_seconds": if age.is_finite() { serde_json::json!(age.round() as i64) } else { serde_json::Value::Null },
        "status": status,
        "control": control,
        "status_path": pipeline_dir().join("train-status.json").display().to_string(),
        "control_path": pipeline_dir().join("train-control.json").display().to_string(),
        "model": model(),
    })
}

/// Write the control file the daemon polls. Returns the merged status.
pub fn control(action: &str) -> Result<serde_json::Value, String> {
    let action = action.trim().to_lowercase();
    if !matches!(action.as_str(), "start" | "stop" | "stop-now") {
        return Err(format!(
            "unknown action '{action}': expected start, stop or stop-now"
        ));
    }
    let dir = pipeline_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let payload = serde_json::json!({
        "action": action,
        "updated_at": now(),
        "written_by": "origin-server",
    });
    let tmp = dir.join("train-control.tmp");
    let final_path = dir.join("train-control.json");
    let mut file = std::fs::File::create(&tmp).map_err(|e| format!("write control: {e}"))?;
    file.write_all(serde_json::to_string_pretty(&payload).unwrap_or_default().as_bytes())
        .map_err(|e| format!("write control: {e}"))?;
    file.flush().map_err(|e| format!("write control: {e}"))?;
    drop(file);
    std::fs::rename(&tmp, &final_path).map_err(|e| format!("replace control: {e}"))?;
    Ok(status())
}
