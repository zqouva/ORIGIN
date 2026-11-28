//! Client for the trained-model inference server.
//!
//! ORIGIN's procedural renderer is a fallback now. When the pipeline has a
//! checkpoint, images come from the diffusion model it trained, and this module
//! is the only place that talks to it.
//!
//! No TLS and no HTTP dependency: the inference server runs on the same host or
//! the same private network, and the operator sets `ORIGIN_INFERENCE_URL`
//! (e.g. `http://127.0.0.1:3010`). An `https://` URL is refused rather than
//! half-supported, because a certificate check that silently does not happen is
//! worse than an error.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    pub path: String,
    pub url: String,
}

impl Endpoint {
    pub fn generate_url(&self) -> String {
        format!("{}/generate", self.path.trim_end_matches('/'))
    }
}

/// Parse `ORIGIN_INFERENCE_URL`. Returns None when unset or unusable, which the
/// caller treats as "no trained model, use the procedural renderer".
pub fn endpoint() -> Option<Endpoint> {
    let raw = std::env::var("ORIGIN_INFERENCE_URL").ok()?;
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let rest = raw.strip_prefix("http://")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, String::new()),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().ok()?),
        None => (authority.to_string(), 80u16),
    };
    if host.is_empty() {
        return None;
    }
    Some(Endpoint { host, port, path, url: raw.to_string() })
}

/// One blocking POST. Called from `spawn_blocking`, never on the runtime thread.
pub fn post_json(ep: &Endpoint, body: &str, timeout: Duration) -> Result<String, String> {
    let addr = (ep.host.as_str(), ep.port)
        .to_socket_addrs()
        .map_err(|e| format!("resolve {}: {e}", ep.host))?
        .next()
        .ok_or_else(|| format!("no address for {}", ep.host))?;

    let mut stream = TcpStream::connect_timeout(&addr, timeout.min(Duration::from_secs(10)))
        .map_err(|e| format!("connect {}: {e}", ep.url))?;
    stream.set_read_timeout(Some(timeout)).ok();
    stream.set_write_timeout(Some(timeout)).ok();

    let request = format!(
        "POST {} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\nAccept: application/json\r\n\r\n{}",
        ep.generate_url(),
        ep.host,
        ep.port,
        body.len(),
        body
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("write: {e}"))?;

    let mut raw = Vec::with_capacity(8192);
    stream
        .take(64 * 1024 * 1024)
        .read_to_end(&mut raw)
        .map_err(|e| format!("read: {e}"))?;

    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "reply has no header terminator".to_string())?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let payload = String::from_utf8_lossy(&raw[split + 4..]).to_string();
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if status != 200 {
        return Err(format!("inference server returned {status}: {}", clip(&payload, 200)));
    }
    if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        return Err("inference server used chunked encoding; expected content-length".into());
    }
    Ok(payload)
}

fn clip(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        out.push('…');
    }
    out
}
