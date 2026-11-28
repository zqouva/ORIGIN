"""Monitoring dashboard: one stdlib HTTP server, no build step, no framework.

    GET /            the page (auto-refreshes from /api/state every 2 s)
    GET /api/state   counts, throughput, loss series, checkpoints, events
    GET /api/manifest licensing manifest as JSON (every kept file + its grant)
    GET /health      liveness for a supervisor

It reads the same SQLite file the workers write, so it is always the truth and
it costs the pipeline nothing: no IPC, no metrics daemon, no extra writes.
"""

from __future__ import annotations

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any
from urllib.parse import urlparse

from .config import Config
from .store import Store

PAGE = """<!doctype html>
<meta charset="utf-8">
<title>ORIGIN pipeline</title>
<meta name="viewport" content="width=device-width,initial-scale=1">
<style>
  :root { color-scheme: dark; --bg:#0d0f14; --panel:#151922; --line:#242b38; --ink:#e6ebf5;
          --dim:#8b97ad; --accent:#7aa2f7; --good:#9ece6a; --warn:#e0af68; --bad:#f7768e; }
  * { box-sizing: border-box; }
  body { margin:0; background:var(--bg); color:var(--ink);
         font:13px/1.5 ui-monospace,SFMono-Regular,Menlo,monospace; }
  header { display:flex; align-items:baseline; gap:16px; padding:18px 22px;
           border-bottom:1px solid var(--line); position:sticky; top:0; background:var(--bg); }
  h1 { font-size:14px; letter-spacing:.16em; text-transform:uppercase; margin:0; font-weight:600; }
  #clock { color:var(--dim); margin-left:auto; }
  main { padding:18px 22px 60px; display:grid; gap:16px;
         grid-template-columns:repeat(auto-fit,minmax(320px,1fr)); }
  section { background:var(--panel); border:1px solid var(--line); border-radius:8px; padding:14px 16px; }
  section h2 { font-size:11px; letter-spacing:.14em; text-transform:uppercase;
               color:var(--dim); margin:0 0 12px; font-weight:600; }
  .grid { display:grid; grid-template-columns:repeat(auto-fit,minmax(96px,1fr)); gap:12px; }
  .stat b { display:block; font-size:20px; font-weight:600; font-variant-numeric:tabular-nums; }
  .stat span { color:var(--dim); font-size:11px; }
  table { width:100%; border-collapse:collapse; font-variant-numeric:tabular-nums; }
  th,td { text-align:left; padding:5px 0; border-bottom:1px solid var(--line); font-size:12px; }
  th { color:var(--dim); font-weight:500; }
  tr:last-child td { border-bottom:none; }
  .best { color:var(--good); }
  .bar { height:6px; background:#202634; border-radius:3px; overflow:hidden; }
  .bar i { display:block; height:100%; background:var(--accent); }
  ul { list-style:none; margin:0; padding:0; }
  li { padding:3px 0; border-bottom:1px solid var(--line); color:var(--dim); font-size:12px; }
  li b { color:var(--ink); font-weight:500; }
  .warn { color:var(--warn); } .error { color:var(--bad); } .info { color:var(--dim); }
  svg { width:100%; height:80px; display:block; }
</style>
<header><h1>ORIGIN pipeline</h1><span id="loop"></span><span id="clock"></span></header>
<main>
  <section><h2>dataset</h2><div class="grid" id="counts"></div></section>
  <section><h2>throughput</h2><div id="rates"></div></section>
  <section><h2>training</h2><div id="train"></div><svg id="loss" viewBox="0 0 300 80" preserveAspectRatio="none"></svg></section>
  <section><h2>buckets</h2><table id="buckets"></table></section>
  <section><h2>checkpoints</h2><table id="cks"></table></section>
  <section><h2>events</h2><ul id="events"></ul></section>
</main>
<script>
const fmt = (n) => (n === undefined || n === null) ? "–" : Number(n).toLocaleString();
const el = (id) => document.getElementById(id);

function stat(label, value) {
  return `<div class="stat"><b>${fmt(value)}</b><span>${label}</span></div>`;
}
function spark(node, series) {
  if (!series || series.length < 2) { node.innerHTML = ""; return; }
  const vs = series.map(p => p.value);
  const lo = Math.min(...vs), hi = Math.max(...vs), span = (hi - lo) || 1;
  const pts = vs.map((v, i) => `${(i / (vs.length - 1)) * 300},${80 - ((v - lo) / span) * 72 - 4}`);
  node.innerHTML = `<polyline fill="none" stroke="#7aa2f7" stroke-width="1.6" points="${pts.join(" ")}"/>`;
}
async function tick() {
  try {
    const s = await (await fetch("/api/state", {cache: "no-store"})).json();
    const c = s.counts || {};
    el("counts").innerHTML =
      stat("samples ready", c.samples_ready) +
      stat("posts indexed", (c.posts_excluded || 0) + (c.posts_queued || 0) + (c.posts_stored || 0)) +
      stat("files stored", c.files) +
      stat("excluded", c.posts_excluded) +
      stat("manifest rows", c.manifest) +
      stat("steps done", s.steps_done);
    const rate = s.ingest_rate || [];
    el("rates").innerHTML = rate.length
      ? `<div>${fmt(Math.round(rate[rate.length - 1].value))} posts+files / min</div><div class="bar" style="margin-top:8px"><i style="width:${
          Math.min(100, rate[rate.length - 1].value / 6)}%"></i></div>`
      : `<div class="info">no acquisition yet</div>`;
    const run = s.run || {};
    el("train").innerHTML =
      `<div>run <b>${run.id ?? "–"}</b> · ${run.status ?? "idle"}${run.detail ? " · " + run.detail : ""}</div>` +
      `<div>latest step <b>${s.latest?.step ?? 0}</b> · val <b>${s.latest?.val_loss?.toFixed?.(4) ?? "–"}</b></div>` +
      `<div class="best">best step ${s.best?.step ?? "–"}${s.best ? " · val " + (s.best.val_loss ?? 0).toFixed(4) : ""}</div>`;
    spark(el("loss"), s.train_loss);
    const buckets = Object.entries(s.buckets || {}).sort((a, b) => b[1] - a[1]).slice(0, 8);
    const max = Math.max(1, ...buckets.map(b => b[1]));
    el("buckets").innerHTML = `<tr><th>grid</th><th>samples</th><th></th></tr>` + buckets.map(([b, n]) =>
      `<tr><td>${b}</td><td>${fmt(n)}</td><td><div class="bar"><i style="width:${(n / max) * 100}%"></i></div></td></tr>`
    ).join("");
    const cks = s.checkpoints || [];
    el("cks").innerHTML = `<tr><th>step</th><th>val loss</th><th>clip</th></tr>` + (cks.length ? cks.map(k =>
      `<tr class="${k.is_best ? "best" : ""}"><td>${k.step}${k.is_best ? " ★" : ""}</td><td>${k.val_loss?.toFixed?.(4) ?? "–"}</td><td>${k.clip ?? "–"}</td></tr>`
    ).join("") : `<tr><td colspan="3" class="info">no checkpoints yet</td></tr>`);
    el("events").innerHTML = (s.events || []).slice(0, 12).map(e =>
      `<li><b>${e.actor}</b> <span class="${e.level}">${e.message}</span></li>`
    ).join("");
    el("clock").textContent = new Date().toLocaleTimeString();
  } catch (err) {
    el("clock").textContent = "dashboard offline";
  }
}
tick(); setInterval(tick, 2000);
</script>
"""


class Dashboard:
    def __init__(self, cfg: Config, store: Store, host: str = "0.0.0.0", port: int = 8788):
        self.cfg = cfg
        self.store = store
        self.host = host
        self.port = port
        self._server: ThreadingHTTPServer | None = None

    def state(self) -> dict[str, Any]:
        summary = self.store.summary()
        cks = self.store.query(
            "SELECT step, val_loss, clip, is_best, created_at FROM checkpoints "
            "ORDER BY step DESC LIMIT 12"
        )
        buckets = {
            row["bucket"]: row["n"]
            for row in self.store.query(
                "SELECT bucket, COUNT(*) AS n FROM samples WHERE status='ready' GROUP BY bucket"
            )
        }
        summary["checkpoints"] = [dict(r) for r in cks]
        summary["buckets"] = buckets
        summary["train_blocked"] = self.store.kv_get("train_blocked")
        summary["policy"] = {
            "grants": len(self.store.query("SELECT 1 FROM manifest")),
            "allowed_ratings": self.cfg.policy.allowed_ratings,
        }
        return summary

    def manifest(self) -> list[dict[str, Any]]:
        return [dict(r) for r in self.store.query("SELECT * FROM manifest ORDER BY stored_at DESC")]

    def handler(self):
        dash = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, fmt: str, *args: Any) -> None:  # quiet
                return

            def _send(self, code: int, body: bytes, ctype: str) -> None:
                self.send_response(code)
                self.send_header("Content-Type", ctype)
                self.send_header("Content-Length", str(len(body)))
                self.send_header("Cache-Control", "no-store")
                self.end_headers()
                self.wfile.write(body)

            def do_GET(self) -> None:  # noqa: N802
                path = urlparse(self.path).path
                if path in ("/", "/index.html"):
                    self._send(200, PAGE.encode(), "text/html; charset=utf-8")
                elif path == "/api/state":
                    self._send(200, json.dumps(dash.state()).encode(), "application/json")
                elif path == "/api/manifest":
                    rows = dash.manifest()
                    body = "\n".join(json.dumps(r) for r in rows).encode()
                    self._send(200, body, "application/x-ndjson")
                elif path == "/health":
                    self._send(200, b'{"ok":true}', "application/json")
                else:
                    self._send(404, b'{"error":"not found"}', "application/json")

        return Handler

    def serve(self) -> None:
        self._server = ThreadingHTTPServer((self.host, self.port), self.handler())
        print(f"dashboard on http://{self.host}:{self.port}", flush=True)
        self._server.serve_forever()

    def start_background(self) -> threading.Thread:
        t = threading.Thread(target=self.serve, daemon=True)
        t.start()
        return t
