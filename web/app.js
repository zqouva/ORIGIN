// ORIGIN client — talks to the Rust server, which calls the C++ core.
'use strict';

const $ = (id) => document.getElementById(id);

// Bind once, tolerate a missing element. A single absent node used to throw
// during boot and leave every later button unwired — which looks exactly like
// "the buttons stopped working".
function on(id, type, fn) {
  const el = $(id);
  if (!el) {
    console.warn('[origin] missing element for binding:', id);
    return;
  }
  el.addEventListener(type, fn);
}

const STYLES = [
  ['photoreal', 'detail preserve'],
  ['painterly', 'flow strokes'],
  ['flat', 'cel + ink'],
  ['manga', 'screen + ink'],
  ['watercolor', 'wash + paper'],
  ['lineart', 'ink only'],
  ['pixel', 'quantised blocks'],
  ['stylecopy', 'needs a reference'],
];

const state = {
  src: null,
  ref: null,
  style: 'photoreal',
  strength: 0.8,
  maxEdge: 0,
  result: null,
  busy: false,
  history: [],
  // Baked .origin styles. A style is ~1.3 KB of statistics, so a whole shelf of
  // them costs less than one thumbnail.
  imported: [],
  styleFile: null,
};

// ------------------------------------------------------------------ health --

async function health() {
  try {
    const r = await fetch('/api/health');
    const d = await r.json();
    const engine = (d.engine || '?').replace(/^ORIGIN core /, 'core ');
    const threads = navigator.hardwareConcurrency || '?';
    $('sbEngine').textContent = engine;
    $('chipAbi').textContent = d.abi ?? '?';
    $('fetchAbi').textContent = `abi ${d.abi ?? '?'}`;
    $('fetchThreads')?.remove?.();
    $('sbThreads').textContent = String(threads);
    $('sbStyles').textContent = (d.styles || []).length + ' styles · ' + (d.styles || []).join(' ');
  } catch {
    $('sbEngine').textContent = 'engine offline';
    $('sbThreads').textContent = 'threads —';
    showError('engine unreachable — is the server running?');
  }
}

// session uptime in the neofetch node
// The trainer is a separate process controlled by two JSON files. The panel
// shows what it wrote and turns two buttons into writes of the control file.
async function trainerStatus() {
  const stateEl = $('trainerState');
  const lineEl = $('trainerLine');
  if (!stateEl || !lineEl) return;
  try {
    const res = await fetch('/api/train/status', { cache: 'no-store' });
    const d = await res.json();
    const st = d.status || {};
    stateEl.textContent = d.running ? 'training' : st.state === 'not-running' ? 'offline' : (st.state || 'idle');
    stateEl.classList.toggle('live', Boolean(d.running));
    const bits = [];
    if (st.step !== undefined) bits.push(`step ${st.step}`);
    if (st.last_loss != null) bits.push(`loss ${Number(st.last_loss).toFixed(3)}`);
    const p = st.progress || {};
    if (p.steps_per_sec) bits.push(`${p.steps_per_sec} steps/s`);
    if (st.steps_per_sec && !p.steps_per_sec) bits.push(`${st.steps_per_sec} steps/s`);
    if (st.samples_ready != null) bits.push(`${st.samples_ready} samples`);
    if (st.synthetic) bits.push('smoke weights');
    if (!d.running && d.status_age_seconds != null) bits.push(`status ${d.status_age_seconds}s old`);
    lineEl.textContent = bits.join(' \u00b7 ') || st.error || (d.status_path ? 'daemon has not written a status yet' : 'no status file');
    const modelEl = $('trainerModel');
    const m = d.model || {};
    if (modelEl) {
      if (m.step != null) {
        modelEl.hidden = false;
        modelEl.textContent = `serving ${m.backend || 'model'} step ${m.step}${m.synthetic ? ' \u2014 smoke weights, not sampleable' : ''}`;
      } else if (st.checkpoint) {
        modelEl.hidden = false;
        modelEl.textContent = `last checkpoint ${String(st.checkpoint).split('/').pop()}`;
      }
    }
  } catch {
    stateEl.textContent = 'unavailable';
  }
}

async function trainerAction(action) {
  try {
    await postJSON('/api/train/control', { action });
    logLine(`trainer: ${action}`);
  } catch (e) {
    showError(`trainer: ${e.message}`);
  }
  trainerStatus();
}

function startUptime() {
  const t0 = Date.now();
  const tick = () => {
    const s = Math.floor((Date.now() - t0) / 1000);
    $('fetchUptime').textContent = s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${s % 60}s`;
  };
  tick();
  setInterval(tick, 1000);
}

// ------------------------------------------------------------------ files --

const stripPrefix = (dataUrl) => {
  const i = dataUrl.indexOf(',');
  return i >= 0 ? dataUrl.slice(i + 1) : dataUrl;
};

function readFile(file) {
  return new Promise((resolve, reject) => {
    const fr = new FileReader();
    fr.onload = () => resolve(String(fr.result));
    fr.onerror = () => reject(fr.error);
    fr.readAsDataURL(file);
  });
}

async function setSource(file) {
  try {
    const dataUrl = await readFile(file);
    const img = new Image();
    img.src = dataUrl;
    await img.decode().catch(() => {});
    setZoom('fit');
    state.src = {
      b64: stripPrefix(dataUrl),
      name: file.name || 'pasted image',
      w: img.naturalWidth || 0,
      h: img.naturalHeight || 0,
    };
    $('srcThumb').innerHTML = '';
    const t = document.createElement('img');
    t.src = dataUrl;
    $('srcThumb').appendChild(t);
    $('imgBefore').src = dataUrl;
    $('imgBefore').hidden = false;
    $('stage').classList.remove('empty');
    $('sourceMeta').textContent = `${state.src.name} · ${state.src.w}×${state.src.h}`;
    $('dims').textContent = `${state.src.w} × ${state.src.h}`;
    setStatus(`loaded ${state.src.name}`);
    clearError();
  } catch (e) {
    showError(`could not read that file: ${e.message || e}`);
  }
}

async function loadSample() {
  try {
    setStatus('fetching sample…');
    const res = await fetch('/sample.png', { cache: 'no-store' });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const blob = await res.blob();
    await setSource(new File([blob], 'sample.png', { type: 'image/png' }));
  } catch (e) {
    showError(`no sample image on this server: ${e.message || e}`);
  }
}

async function setReference(file) {
  try {
    const dataUrl = await readFile(file);
    state.ref = { b64: stripPrefix(dataUrl), name: file.name };
    $('refMeta').textContent = file.name;
    $('dropRef').classList.add('has-ref');
    setStatus(`reference: ${file.name}`);
  } catch (e) {
    showError(`could not read the reference: ${e.message || e}`);
  }
}

function pickFile(handler) {
  const input = document.createElement('input');
  input.type = 'file';
  input.accept = 'image/*';
  input.style.display = 'none';
  document.body.appendChild(input);
  input.addEventListener('change', () => {
    if (input.files && input.files[0]) handler(input.files[0]);
    input.value = '';
    input.remove();
  });
  input.click();
}

function wireDrop(el, handler) {
  el.addEventListener('click', () => pickFile(handler));
  el.addEventListener('dragover', (e) => {
    e.preventDefault();
    el.classList.add('hot');
  });
  el.addEventListener('dragleave', () => el.classList.remove('hot'));
  el.addEventListener('drop', (e) => {
    e.preventDefault();
    el.classList.remove('hot');
    const f = e.dataTransfer?.files?.[0];
    if (f) handler(f);
  });
}

// ------------------------------------------------------------------ status --

function setStatus(msg, cls) {
  const el = $('status');
  el.textContent = msg;
  el.className = 'mk-status' + (cls ? ' ' + cls : '');
}

function showError(msg) {
  $('errorText').textContent = msg;
  $('errorBanner').hidden = false;
  setStatus(msg, 'err');
}

function clearError() {
  $('errorBanner').hidden = true;
}

// ------------------------------------------------------------------ render --

const fmt = (n, d = 2) => (n === null || n === undefined || Number.isNaN(n) ? '—' : Number(n).toFixed(d));
const styleNote = (id) => (STYLES.find((s) => s[0] === id) || ['', ''])[1];

function metricClass(key, v) {
  if (key === 'ssim') return v > 0.85 ? 'good' : v > 0.6 ? 'mid' : 'bad';
  if (key === 'detail_corr') return v > 0.9 ? 'good' : v > 0.7 ? 'mid' : 'bad';
  if (key === 'sharpness') return v > 0.6 && v < 1.35 ? 'good' : v > 0.4 && v < 1.8 ? 'mid' : 'bad';
  if (key === 'coherence') return v > 0.9 ? 'good' : v > 0.7 ? 'mid' : 'bad';
  if (key === 'edge_iou') return v > 0.6 ? 'good' : v > 0.3 ? 'mid' : 'bad';
  if (key === 'delta_e') return v < 12 ? 'good' : v < 22 ? 'mid' : 'bad';
  return '';
}

function renderMetrics(m) {
  const wrap = $('metrics');
  $('metricsNote').textContent = m ? `${m.width}×${m.height} · ${m.threads}t` : 'no render yet';
  if (!m) {
    wrap.innerHTML = '';
    return;
  }
  const items = [
    ['ssim', fmt(m.ssim, 3), metricClass('ssim', m.ssim), 'structural similarity to the source'],
    ['detail', fmt(m.detail_corr, 3), metricClass('detail_corr', m.detail_corr), 'correlation of fine detail with the source'],
    ['sharpness', fmt(m.sharpness, 2) + '×', metricClass('sharpness', m.sharpness), 'mean gradient vs source (1.0 = preserved)'],
    ['edge iou', fmt(m.edge_iou, 3), metricClass('edge_iou', m.edge_iou), 'edge overlap with the source'],
    ['palette ΔE', fmt(m.delta_e, 1), metricClass('delta_e', m.delta_e), 'mean palette distance to the reference'],
    ['coherence', fmt(m.coherence, 3), metricClass('coherence', m.coherence), 'flat-surface label agreement'],
    ['eigen λ', m.eigen.map((v) => fmt(v, 0)).join(' / '), '', 'CIELAB covariance eigenvalues'],
    ['core', fmt(m.seconds * 1000, 0) + ' ms', '', `C++ core time · ${m.threads} threads`],
  ];
  wrap.innerHTML = items
    .map(
      ([k, v, c, t]) =>
        `<div class="metric" title="${t}"><div class="k">${k}</div><div class="v ${c}">${v}</div></div>`
    )
    .join('');
}

function pushHistory(url, label, m) {
  const entry = { url, label, m };
  state.history.unshift(entry);
  state.history = state.history.slice(0, 10);
  renderHistory();
}

function renderHistory() {
  const wrap = $('history');
  $('historyCount').textContent = `${state.history.length} render${state.history.length === 1 ? '' : 's'}`;
  if (!state.history.length) {
    wrap.innerHTML = '<div class="history-empty">renders appear here</div>';
    return;
  }
  wrap.innerHTML = state.history
    .map(
      (h, i) =>
        `<button class="thumb${i === 0 ? ' on' : ''}" data-i="${i}" title="${h.label}">
           <img src="${h.url}" alt="${h.label}" />
           <span>${h.label}</span>
         </button>`
    )
    .join('');
}

async function postJSON(path, body) {
  const res = await fetch(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  let data = null;
  try {
    data = await res.json();
  } catch {
    throw new Error(`HTTP ${res.status} — malformed response`);
  }
  if (!res.ok || !data.ok) throw new Error(data.error || `HTTP ${res.status}`);
  return data;
}

function applyResult(data, label) {
  const url = 'data:image/png;base64,' + data.png;
  state.result = { b64: data.png, metrics: data.metrics };
  $('imgAfter').src = url;
  $('afterWrap').hidden = false;
  $('splitter').hidden = !$('splitOn').checked;
  $('btnDownload').hidden = false;
  renderMetrics(data.metrics);
  if (data.metrics) {
    const m = data.metrics;
    $('dims').textContent = `${m.source_width}×${m.source_height} → ${m.width}×${m.height} · ${fmt(m.seconds * 1000, 0)} ms`;
    $('tbFile').textContent = state.style;
    $('tbTag').textContent = `${fmt(m.seconds * 1000, 0)} ms`;
  }
  pushHistory(url, `${label} ${fmt(state.strength, 2)}`, data.metrics);
  $('stage').classList.remove('empty');
  $('stage').classList.remove('prompt-only');
  $('imgBefore').hidden = false;
}

function setBusy(on, msg) {
  state.busy = on;
  $('btnRun').disabled = on;
  $('btnBench').disabled = on;
  $('btnExpand').disabled = on;
  if (on) {
    setStatus(msg, 'busy');
  }
}

async function run() {
  if (state.busy || !state.src) return;
  setBusy(true, `rendering ${state.style} at ${state.maxEdge ? state.maxEdge + 'px compute' : 'native'}…`);
  try {
    const body = {
      image: state.src.b64,
      style: state.style,
      strength: state.strength,
      max_edge: state.maxEdge,
      screentone: false,
    };
    if (state.styleFile) {
      body.style_file = state.styleFile;
    } else if (state.style === 'stylecopy') {
      if (!state.ref) throw new Error('stylecopy needs a reference image — drop one under Style reference');
      body.reference = state.ref.b64;
    }
    const t0 = performance.now();
    const data = await postJSON('/api/stylize', body);
    const wall = performance.now() - t0;
    applyResult(data, state.style);
    setStatus(
      `${state.style} · core ${fmt(data.metrics.seconds * 1000, 0)} ms · round trip ${fmt(wall, 0)} ms`,
      'ok'
    );
    clearError();
  } catch (e) {
    showError(String(e.message || e));
  } finally {
    setBusy(false);
  }
}

// --------------------------------------------------------------- benchmark --

async function benchmark() {
  if (state.busy || !state.src) return;
  setBusy(true, 'benchmarking all eight styles…');
  showPane('bench');
  $('benchBody').innerHTML = '';
  $('benchMeta').textContent = 'running…';
  const rows = [];
  const t0 = performance.now();
  try {
    for (const [style] of STYLES) {
      if (style === 'stylecopy' && !state.ref) {
        rows.push(`<tr><td>${style}</td><td colspan="8" class="muted">skipped — no reference</td></tr>`);
        $('benchBody').innerHTML = rows.join('');
        continue;
      }
      setStatus(`benchmark · ${style}`, 'busy');
      try {
        const body = {
          image: state.src.b64,
          style,
          strength: state.strength,
          max_edge: state.maxEdge,
          screentone: false,
        };
        if (style === 'stylecopy') body.reference = state.ref.b64;
        const data = await postJSON('/api/stylize', body);
        const m = data.metrics;
        rows.push(
          `<tr><td class="n">${style}</td><td>${fmt(m.seconds * 1000, 0)}</td>` +
            `<td>${fmt(m.ssim, 3)}</td><td>${fmt(m.psnr, 1)}</td>` +
            `<td>${fmt(m.edge_iou, 3)}</td><td>${fmt(m.delta_e, 1)}</td>` +
            `<td>${fmt(m.sharpness, 2)}</td><td>${fmt(m.detail_corr, 3)}</td>` +
            `<td>${m.width}×${m.height}</td></tr>`
        );
        $('benchBody').innerHTML = rows.join('');
      } catch (e) {
        rows.push(`<tr><td>${style}</td><td colspan="8" class="err">${e.message}</td></tr>`);
        $('benchBody').innerHTML = rows.join('');
      }
    }
    $('benchMeta').textContent = `${fmt(performance.now() - t0, 0)} ms total`;
    setStatus('benchmark complete', 'ok');
  } finally {
    setBusy(false);
  }
}

// ------------------------------------------------------------------ expand --

async function expandCanvas(px = 160) {
  if (state.busy || !state.src) return;
  setBusy(true, `synthesising ${px}px of new canvas…`);
  try {
    const data = await postJSON('/api/expand', {
      image: state.src.b64,
      left: px,
      right: px,
      top: px,
      bottom: px,
      patch: 24,
      overlap: 8,
    });
    applyResult(data, `expand ${px}`);
    setStatus(`canvas expanded by ${px} px on every side`, 'ok');
  } catch (e) {
    showError(String(e.message || e));
  } finally {
    setBusy(false);
  }
}

// ------------------------------------------------------------------- split --

function wireSplitter() {
  const stage = $('stage');
  let dragging = false;
  const move = (clientX) => {
    const r = stage.getBoundingClientRect();
    const p = Math.max(2, Math.min(98, ((clientX - r.left) / r.width) * 100));
    stage.style.setProperty('--split', p + '%');
  };
  $('splitter').addEventListener('pointerdown', (e) => {
    dragging = true;
    e.stopPropagation();
    e.target.setPointerCapture(e.pointerId);
  });
  window.addEventListener('pointermove', (e) => {
    if (dragging) move(e.clientX);
  });
  window.addEventListener('pointerup', () => (dragging = false));
  stage.addEventListener('dblclick', () => stage.style.setProperty('--split', '50%'));
  $('splitOn').addEventListener('change', (e) => {
    $('splitter').hidden = !e.target.checked || $('afterWrap').hidden;
    stage.classList.toggle('no-split', !e.target.checked);
  });
}

// -------------------------------------------------------------------- zoom --

const zoom = { active: false, scale: 1, x: 0, y: 0 };

function oneToOne() {
  const img = $('imgBefore');
  return img && img.clientWidth > 0 ? img.naturalWidth / img.clientWidth : 1;
}

function applyZoom() {
  const stage = $('stage');
  if (!zoom.active) {
    stage.style.transform = '';
    stage.classList.remove('zoomed');
    $('stageWrap').classList.remove('grab');
    document.querySelectorAll('[data-zoom]').forEach((b) => b.classList.toggle('on', b.dataset.zoom === 'fit'));
    return;
  }
  const s = Math.max(0.2, Math.min(8, zoom.scale));
  zoom.scale = s;
  stage.classList.add('zoomed');
  stage.style.transform = `translate(${zoom.x}px, ${zoom.y}px) scale(${s})`;
  $('stageWrap').classList.add('grab');
  const isOne = Math.abs(s - oneToOne()) < 0.01;
  document.querySelectorAll('[data-zoom]').forEach((b) =>
    b.classList.toggle('on', b.dataset.zoom === (isOne ? '1' : 'none'))
  );
}

function setZoom(mode) {
  if (mode === 'fit') {
    zoom.active = false;
    zoom.scale = 1;
    zoom.x = zoom.y = 0;
  } else if (mode === '1') {
    zoom.active = true;
    zoom.scale = oneToOne();
    zoom.x = zoom.y = 0;
  } else if (mode === 'in') {
    const base = zoom.active ? zoom.scale : 1;
    zoom.active = true;
    zoom.scale = base * 1.25;
  } else if (mode === 'out') {
    const base = zoom.active ? zoom.scale : 1;
    zoom.active = true;
    zoom.scale = Math.max(0.2, base / 1.25);
  }
  applyZoom();
}

function wireZoom() {
  document.querySelectorAll('[data-zoom]').forEach((b) =>
    b.addEventListener('click', () => setZoom(b.dataset.zoom))
  );
  const wrap = $('stageWrap');
  wrap.addEventListener('wheel', (e) => {
    if (!state.result) return;
    e.preventDefault();
    if (!zoom.active) {
      zoom.active = true;
      zoom.scale = 1;
    }
    zoom.scale *= e.deltaY < 0 ? 1.1 : 0.9;
    applyZoom();
  }, { passive: false });

  let panning = false;
  let last = { x: 0, y: 0 };
  wrap.addEventListener('pointerdown', (e) => {
    if (!zoom.active || e.target === $('splitter')) return;
    panning = true;
    last = { x: e.clientX, y: e.clientY };
    wrap.setPointerCapture(e.pointerId);
    wrap.style.cursor = 'grabbing';
  });
  wrap.addEventListener('pointermove', (e) => {
    if (!panning) return;
    zoom.x += e.clientX - last.x;
    zoom.y += e.clientY - last.y;
    last = { x: e.clientX, y: e.clientY };
    applyZoom();
  });
  wrap.addEventListener('pointerup', () => {
    panning = false;
    wrap.style.cursor = '';
  });
}

// ----------------------------------------------------------------- console --

const CONSOLE_KEY = 'origin.console.v1';

function logLine(text, cls = '') {
  const el = document.createElement('div');
  el.className = 'line' + (cls ? ' ' + cls : '');
  el.textContent = text;
  $('consoleLog').appendChild(el);
  $('consoleLog').scrollTop = $('consoleLog').scrollHeight;
  const lines = [...$('consoleLog').children].slice(-200);
  try {
    localStorage.setItem(CONSOLE_KEY, JSON.stringify(lines.map((l) => ({ t: l.textContent, c: l.className }))));
  } catch { /* storage is optional */ }
}

function restoreConsole() {
  try {
    const raw = localStorage.getItem(CONSOLE_KEY);
    if (!raw) return;
    const items = JSON.parse(raw);
    for (const it of items) {
      const el = document.createElement('div');
      el.className = it.c || 'line';
      el.textContent = it.t;
      $('consoleLog').appendChild(el);
    }
  } catch { /* ignore */ }
}

function toggleConsole(force) {
  const panel = $('consolePanel');
  const open = force !== undefined ? force : panel.hidden;
  panel.hidden = !open;
  for (const id of ['btnConsole', 'btnConsoleTop']) {
    $(id)?.setAttribute('aria-pressed', String(open));
  }
  if (open) $('consoleCmd').focus();
}

// bottom output tabs: session renders / benchmark table
function showPane(name) {
  document.querySelectorAll('.mk-btn.sel').forEach((t) => t.classList.toggle('on', t.dataset.pane === name));
  $('paneSession').classList.toggle('on', name === 'session');
  $('paneBench').classList.toggle('on', name === 'bench');
}

function wirePanes() {
  document.querySelectorAll('.mk-btn.sel[data-pane]').forEach((t) =>
    t.addEventListener('click', () => showPane(t.dataset.pane))
  );
  document.querySelectorAll('[data-rail]').forEach((b) =>
    b.addEventListener('click', () => {
      document.querySelectorAll('[data-rail]').forEach((x) => x.classList.toggle('on', x === b));
      if (b.dataset.rail === 'fetch') {
        const node = $('fetchNode');
        node.open = true;
        node.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      } else if (b.dataset.rail === 'metrics') {
        $('metrics').scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      } else {
        document.querySelector('.tree').scrollTo({ top: 0, behavior: 'smooth' });
      }
    })
  );
}

async function execCommand(raw) {
  const line = raw.trim();
  if (!line) return;
  logLine('> ' + line, 'cmd');
  const [cmd, ...args] = line.split(/\s+/);
  switch (cmd.toLowerCase()) {
    case 'help':
      logLine('stylize <style> [strength] [edge]   e.g. stylize painterly 0.85');
      logLine('expand <px>                          synthesise canvas');
      logLine('metrics                              last measured numbers');
      logLine('save | clear | fit | 1:1              output and view');
      logLine('styles                               list styles');
      break;
    case 'styles':
      logLine(STYLES.map(([id, note]) => `${id} (${note})`).join('\n'));
      break;
    case 'stylize': {
      const style = (args[0] || '').toLowerCase();
      if (!style || !STYLES.some(([id]) => id === style)) {
        logLine(`unknown style "${args[0] || ''}" — try: ${STYLES.map(([id]) => id).join(', ')}`, 'err');
        break;
      }
      state.style = style;
      selectStyle(style, false);
      if (args[1] !== undefined) {
        const s = Number(args[1]);
        if (Number.isFinite(s)) {
          state.strength = Math.max(0, Math.min(1, s));
          $('strength').value = String(state.strength);
          $('valStrength').textContent = state.strength.toFixed(2);
          const fill = $('strengthFill');
    if (fill) fill.style.width = state.strength * 100 + '%';
        }
      }
      if (args[2] !== undefined) {
        const e = Number(args[2]);
        if (Number.isFinite(e)) {
          state.maxEdge = Math.max(0, Math.min(2048, Math.round(e)));
          $('maxEdge').value = String(state.maxEdge);
          $('valEdge').textContent = state.maxEdge ? state.maxEdge + ' px' : 'native';
        }
      }
      await run();
      break;
    }
    case 'expand': {
      const px = args[0] === undefined ? 160 : Math.max(16, Math.min(512, Math.round(Number(args[0]) || 160)));
      await expandCanvas(px);
      break;
    }
    case 'metrics': {
      const m = state.result?.metrics;
      if (!m) {
        logLine('no render yet', 'err');
        break;
      }
      logLine(
        `ssim ${fmt(m.ssim, 3)} · detail ${fmt(m.detail_corr, 3)} · sharpness ${fmt(m.sharpness, 2)}× · ` +
          `edge iou ${fmt(m.edge_iou, 3)} · ΔE ${fmt(m.delta_e, 1)} · coherence ${fmt(m.coherence, 3)}`
      );
      logLine(`${m.width}×${m.height} out · ${fmt(m.seconds * 1000, 0)} ms · ${m.threads} threads`);
      break;
    }
    case 'save':
      download();
      logLine('saved');
      break;
    case 'fit':
      setZoom('fit');
      break;
    case '1:1':
      setZoom('1');
      break;
    case 'clear':
      $('consoleLog').innerHTML = '';
      try { localStorage.removeItem(CONSOLE_KEY); } catch { /* ignore */ }
      break;
    default:
      logLine(`unknown command "${cmd}" — type help`, 'err');
  }
}

function wireConsole() {
  restoreConsole();
  document.querySelectorAll('[data-console], #btnConsole, #btnConsoleTop').forEach((b) =>
    b.addEventListener('click', () => toggleConsole())
  );
  $('consoleClear').addEventListener('click', () => {
    $('consoleLog').innerHTML = '';
    try { localStorage.removeItem(CONSOLE_KEY); } catch { /* ignore */ }
  });
  $('consoleForm').addEventListener('submit', (e) => {
    e.preventDefault();
    const v = $('consoleCmd').value;
    $('consoleCmd').value = '';
    execCommand(v);
  });
}

// ---------------------------------------------------------------- download --

function download() {
  if (!state.result) return;
  const a = document.createElement('a');
  a.href = 'data:image/png;base64,' + state.result.b64;
  a.download = `origin-${state.style}.png`;
  a.click();
}

// ------------------------------------------------------------------- boot ---

function selectStyle(id, announce = true) {
  state.style = id;
  state.styleFile = null;
  [...$('styleGrid').children].forEach((c) => c.classList.toggle('on', c.dataset.style === id));
  [...$('styleImported').children].forEach((c) => c.classList.remove('on'));
  if (announce) {
    if (id === 'stylecopy' && !state.ref) {
      setStatus('stylecopy selected — drop a reference image first');
    } else {
      setStatus(`${id} · ${styleNote(id)}`);
    }
  }
}

// -------------------------------------------------------------- aai -------

async function aaiQuotient() {
  const traces = [];
  for (let i = 0; i < 6; i++) {
    const inputs = [];
    const outputs = [];
    for (let j = 0; j < 4; j++) {
      const v = (i + j) % 6;
      inputs.push(v);
      outputs.push(v % 2);
    }
    traces.push({ inputs, outputs });
  }
  try {
    const d = await postJSON('/api/aai/quotient', { traces, prefix: [], input: 4 });
    const unseen = await postJSON('/api/aai/quotient', { traces, prefix: [], input: 99 });
    const p = d.prediction;
    $('aaiOut').value =
      `quotient: ${d.states} states from ${d.observations} observations (${d.merged_pairs} merges)\n` +
      (p.known ? `f(4) = ${p.output}   evidence ${p.evidence}` : 'f(4): no evidence — declined') +
      `\nunseen symbol 99: ${unseen.prediction.known ? 'ANSWERED' : 'DECLINED (no evidence)'}`;
  } catch (e) {
    showError(`quotient: ${e.message || e}`);
  }
}

async function aaiAcquire() {
  const pairs = Array.from({ length: 6 }, (_, n) => [n, 2 * n + 1]);
  try {
    const d = await postJSON('/api/aai/acquire', {
      pairs,
      cost: 4,
      held_out: [[11, 23], [42, 85], [1000, 2001]],
    });
    $('aaiOut').value =
      `program: ${d.program || 'none within bound'}\n` +
      `cost ${d.cost ?? '—'} · ${d.candidates} candidates · fits ${d.fits}/${d.total}\n` +
      d.held_out.map((h) => `f(${h.input}) = ${h.got} ${h.correct ? 'ok' : 'WRONG'}`).join('\n');
  } catch (e) {
    showError(`acquire: ${e.message || e}`);
  }
}


// ------------------------------------------------------------ create -----

let currentProfile = '';

function setMode(mode) {
  document.querySelectorAll('#modeSeg button').forEach((b) =>
    b.classList.toggle('on', b.dataset.mode === mode)
  );
  $('modePrompt').hidden = mode !== 'prompt';
  $('modePhoto').hidden = mode !== 'photo';
}

// The browser knows far more image formats than the C++ decoder: let it decode
// anything it can and hand the engine a PNG. This is what makes "any format"
// true without shipping a decoder per format.
async function toPngFile(file) {
  if (/^image\/(png|jpeg)$/.test(file.type)) return file;
  const bmp = await createImageBitmap(file);
  const c = document.createElement('canvas');
  c.width = bmp.width;
  c.height = bmp.height;
  c.getContext('2d').drawImage(bmp, 0, 0);
  const blob = await new Promise((res) => c.toBlob(res, 'image/png'));
  const base = (file.name || 'image').replace(/\.[^.]+$/, '');
  return new File([blob], `${base}.png`, { type: 'image/png' });
}

async function pickPhoto(file) {
  if (!file) return;
  try {
    const png = await toPngFile(file);
    await setSource(png);
    setMode('photo');
  } catch (e) {
    showError(`cannot read that image: ${e.message || e}`);
  }
}

async function importLoraFile(file) {
  if (!file) return;
  $('loraNote').hidden = false;
  $('loraNote').textContent = 'Reading…';
  try {
    const data = await new Promise((res, rej) => {
      const r = new FileReader();
      r.onload = () => res(String(r.result).split(',')[1] || '');
      r.onerror = rej;
      r.readAsDataURL(file);
    });
    const d = await postJSON('/api/lora', {
      name: file.name.replace(/\.[^.]+$/, ''),
      data,
    });
    $('loraNote').textContent =
      `${d.tensors} tensors · rank ${d.rank ?? '?'} · ${(d.tags || []).slice(0, 3).join(', ')}`;
    feedLoaded = false;
    loadFeed(true);
  } catch (e) {
    $('loraNote').textContent = String(e.message || e);
  }
}

async function toggleFollow() {
  if (!acct.signedIn) return openAuth();
  if (!currentProfile) return;
  try {
    const d = await postJSON('/api/follow', { name: currentProfile });
    await loadProfile(currentProfile);
    setStatus(d.following ? `following ${currentProfile}` : `unfollowed ${currentProfile}`, 'ok');
  } catch (e) {
    showError(`follow: ${e.message || e}`);
  }
}

// ---------------------------------------------------------------- views ---

const views = ['studio', 'feed', 'chats', 'notices', 'community', 'profile'];
let feedLoaded = false;
const feedState = { cursor: 0, sort: 'new', items: [], done: false };

function setView(name) {
  if (!views.includes(name)) name = 'studio';
  views.forEach((v) => {
    const el = $(`view-${v}`);
    if (el) {
      el.classList.toggle('on', v === name);
      el.hidden = v !== name;
    }
  });
  document.querySelectorAll('.nav-item, .tab').forEach((b) =>
    b.classList.toggle('on', b.dataset.view === name)
  );
  $('rail').classList.remove('open');
  if (location.hash !== `#${name}`) history.replaceState(null, '', `#${name}`);
  if (name === 'feed' && !feedLoaded) loadFeed(true);
  if (name === 'chats') loadGallery();
  if (name === 'notices') loadNotices();
  if (name === 'profile') loadProfile(acct.signedIn ? acct.name : '');
  if (name !== 'studio') $('consolePanel').hidden = true;
}

function paletteFor(seed) {
  // deterministic swatches from a string: same style, same colours, always.
  let h = 0;
  for (let i = 0; i < seed.length; i++) h = (h * 31 + seed.charCodeAt(i)) >>> 0;
  const hues = [210, 265, 190, 350, 35, 150];
  return hues.map((base, i) => {
    const hue = (base + (h % 40) - 20 + i * 7 + 360) % 360;
    const sat = 45 + ((h >> (i * 3)) % 30);
    const lig = i % 2 ? 68 + (i * 3) % 12 : 32 + (i * 4) % 14;
    return `hsl(${hue} ${sat}% ${lig}%)`;
  });
}

function lum(hex) {
  const m = /^#([0-9a-f]{6})$/i.exec(hex || '');
  if (!m) return 0.5;
  const n = parseInt(m[1], 16);
  return (0.2126 * ((n >> 16) & 255) + 0.7152 * ((n >> 8) & 255) + 0.0722 * (n & 255)) / 255;
}

function feedCard(item) {
  // A near-black swatch at the start reads as a hole in the card, not a colour.
  const raw = Array.isArray(item.palette) && item.palette.length ? item.palette : paletteFor(item.name || item.id);
  const pal = [...raw].sort((a, b) => lum(b) - lum(a));
  let h = 0;
  for (const c of String(item.id || item.name)) h = (h * 17 + c.charCodeAt(0)) >>> 0;
  const shape = h % 5 === 0 ? 'tall' : h % 3 === 0 ? 'short' : '';
  const tags = (item.tags || []).map((t) => `<span class="mini-tag">${esc(t)}</span>`).join('');
  const sample = item.sample ? '<span class="mini-tag purple">sample</span>' : '';
  return `<article class="card" data-id="${esc(item.id)}">
    <div class="card-art ${shape}">${pal.slice(0, 6).map((c) => `<i style="background:${esc(c)}"></i>`).join('')}</div>
    <div class="card-body">
      <span class="card-title">${esc(item.name || 'untitled')}</span>
      <span class="card-row"><span class="dot">${esc((item.author || '?')[0].toUpperCase())}</span>${esc(item.author || 'unknown')}${item.uses ? ` · ${item.uses} uses` : ''}</span>
      <span class="card-tags">${tags}${sample}</span>
    </div>
  </article>`;
}

function esc(s) {
  return String(s == null ? '' : s).replace(/[&<>"']/g, (c) =>
    ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]
  );
}

async function loadFeed(reset) {
  const grid = $('feedGrid');
  if (!grid) return;
  if (reset) {
    feedState.cursor = 0;
    feedState.items = [];
    feedState.done = false;
    grid.innerHTML = '<p class="feed-empty">loading</p>';
  }
  if (feedState.done) return;
  try {
    const d = await (
      await fetch(
        `/api/feed?cursor=${feedState.cursor}&limit=12&sort=${feedState.sort}`
      )
    ).json();
    feedState.items = feedState.items.concat(d.items || []);
    feedState.cursor = d.next == null ? feedState.items.length : d.next;
    feedState.done = d.next == null;
    renderFeed();
  } catch (e) {
    grid.innerHTML = `<p class="feed-empty">feed unavailable: ${esc(e.message || e)}</p>`;
  }
}

function renderFeed() {
  const q = ($('q')?.value || '').trim().toLowerCase();
  const items = feedState.items.filter(
    (i) => !q || `${i.name} ${i.author} ${(i.tags || []).join(' ')}`.toLowerCase().includes(q)
  );
  $('feedGrid').innerHTML = items.length
    ? items.map(feedCard).join('')
    : '<p class="feed-empty">nothing matches that search</p>';
  $('btnFeedMore').hidden = feedState.done;
}


// --------------------------------------------------------------- gallery ---
// "Chats" is the account's images: every render made while signed in, served
// from state/media so it survives a reload and shows on the public profile.

function shotCard(img) {
  return `<figure class="shot" data-shot="${esc(img.url)}">
    <img src="${esc(img.url)}" alt="${esc(img.prompt || 'render')}" loading="lazy" />
    <figcaption class="shot-meta"><span>${esc(img.prompt || 'untitled')}</span><span>${(img.created || '').slice(5, 10)}</span></figcaption>
  </figure>`;
}

async function loadGallery() {
  const grid = $('galleryGrid');
  if (!grid) return;
  if (!acct.signedIn) {
    grid.innerHTML = '';
    $('galleryEmpty').hidden = false;
    $('galleryEmpty').querySelector('b').textContent = 'Sign in to keep images';
    $('galleryEmpty').querySelector('span').textContent = 'Renders are stored on your account';
    return;
  }
  try {
    const d = await (await fetch('/api/gallery')).json();
    const items = d.items || [];
    grid.innerHTML = items.map(shotCard).join('');
    $('galleryEmpty').hidden = items.length > 0;
    if (!items.length) {
      $('galleryEmpty').querySelector('b').textContent = 'Nothing yet';
      $('galleryEmpty').querySelector('span').textContent = 'Images you generate land here';
    }
  } catch (e) {
    grid.innerHTML = `<p class="meta">gallery unavailable: ${esc(e.message || e)}</p>`;
  }
}

// -------------------------------------------------------------- activity ---
const NOTICE_ICON = { follow: 'person', style: 'star', forum: 'forum', update: 'bolt' };

function paintBadges(unread) {
  const n = Number(unread) || 0;
  ['railBadge', 'topBadge', 'tabBadge'].forEach((id) => {
    const el = $(id);
    if (!el) return;
    el.hidden = n <= 0;
    el.textContent = n > 99 ? '99+' : String(n);
  });
}

async function loadNotices() {
  const box = $('noticesList');
  if (!box) return;
  if (!acct.signedIn) {
    box.innerHTML = '<p class="meta">Sign in to see follows, forum posts and updates.</p>';
    paintBadges(0);
    $('noticeCompose').hidden = true;
    return;
  }
  try {
    const d = await (await fetch('/api/notifications')).json();
    const items = d.items || [];
    paintBadges(d.unread || 0);
    $('noticeCompose').hidden = !['owner', 'admin'].includes(acct.role || '');
    box.innerHTML = items.length
      ? items
          .map(
            (n) => `<article class="notice ${n.read ? '' : 'unread'}" data-link="${esc(n.link || '')}">
        <span class="n-ico"><img class="ico" src="/icons/${NOTICE_ICON[n.kind] || 'bolt'}.svg" alt="" /></span>
        <span class="n-body">
          <span class="n-kind">${esc(n.kind)}</span>
          <b>${esc(n.title || n.kind)}</b>
          <small>${esc(n.from)}${n.body ? ' · ' + esc(n.body) : ''} · ${esc((n.created || '').slice(0, 10))}</small>
        </span>
      </article>`
          )
          .join('')
      : '<p class="meta">Nothing yet. Follows, forum posts and updates arrive here.</p>';
  } catch (e) {
    box.innerHTML = `<p class="meta">activity unavailable: ${esc(e.message || e)}</p>`;
  }
}

async function markNoticesRead() {
  if (!acct.signedIn) return;
  try {
    await postJSON('/api/notifications/read', {});
    paintBadges(0);
    loadNotices();
  } catch (e) {
    showError(`activity: ${e.message || e}`);
  }
}

async function postNotice() {
  const title = $('noticeTitle').value.trim();
  if (!title) return showError('give the update a title');
  try {
    await postJSON('/api/notices', { title, body: $('noticeBody').value.trim() });
    $('noticeTitle').value = '';
    $('noticeBody').value = '';
    $('noticeNote').hidden = false;
    $('noticeNote').textContent = 'posted to every account';
    loadNotices();
  } catch (e) {
    $('noticeNote').hidden = false;
    $('noticeNote').textContent = String(e.message || e);
  }
}

function promptSeed(text) {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

// The look panel: every control here is one parameter the renderer already has,
// so what you choose is what the description carries. No hidden rewriter.
const PALETTES = {
  none: null,
  violet: ['#2b1d3a', '#8b5cf6', '#f7e9ff'],
  ember: ['#2a0f0a', '#e2603a', '#ffe9c9'],
  teal: ['#06222a', '#2f9e9e', '#e8fff9'],
  noir: ['#08080a', '#4a4a52', '#f2f2f4'],
  sakura: ['#2f1a26', '#d98aa8', '#fff1f4'],
};

function currentLook() {
  const look = { shade: $('lookShade').value };
  const module = $('lookModule')?.value;
  if (module && module !== 'origin') look.module = module;
  const light = $('lookLight').value;
  if (light !== 'auto') look.light = light;
  const pal = PALETTES[$('lookPalette').value];
  if (pal) look.palette = pal;
  const ch = $('lookChar').value.trim();
  if (ch) look.character = ch;
  const ex = $('lookExpr').value;
  if (ex !== 'auto') look.expression = ex;
  const lens = $('lookLens').value;
  if (lens !== 'none') look.lens = lens;
  return look;
}

async function imagine() {
  const text = $('imaginePrompt').value.trim();
  if (!text) return showError('type a prompt first');
  const btn = $('btnImagine');
  btn.disabled = true;
  $('imagineNote').textContent = 'composing the frame…';
  try {
    const [w, h] = ($('imagineSize')?.value || '640x480').split('x').map(Number);
    const d = await postJSON('/api/generate', {
      description: text,
      width: w,
      height: h,
      seed: promptSeed(text),
      look: currentLook(),
    });
    const url = 'data:image/png;base64,' + d.png;
    state.result = { b64: d.png, metrics: null };
    $('imgAfter').src = url;
    $('afterWrap').hidden = false;
    $('imgBefore').hidden = true;
    $('splitter').hidden = true;
    $('stage').classList.add('prompt-only');
    $('stage').classList.remove('empty');
    $('btnDownload').hidden = false;
    pushHistory(url, `imagine · ${text.slice(0, 20)}`);
    $('tbTag').textContent = 'composed';
    // Which engine made these pixels: the trained model when one is configured,
    // the procedural renderer otherwise. The reply says so, so the client repeats
    // it instead of implying every frame came from the same place.
    const engine = d.engine === 'diffusion' ? 'model' : 'renderer';
    $('dims').textContent = `${w}×${h} · ${engine} · ${Math.round(d.total_ms)} ms`;
    renderPromptReport(d);
    if (acct.signedIn) loadGallery();
    if (d.engine_note) {
      $('imagineNote').hidden = false;
      $('imagineNote').textContent = d.engine_note;
    } else {
      $('imagineNote').hidden = true;
    }
  } catch (e) {
    $('imagineNote').textContent = `failed: ${e.message || e}`;
    showError(`imagine: ${e.message || e}`);
  } finally {
    btn.disabled = false;
  }
}


// The compiler's own account of what it read: every tag with its weight, and
// the parameters those weights resolved to. No hidden prompt rewriting.
function renderPromptReport(d) {
  const pr = d.prompt || {};
  const terms = pr.terms || [];
  const placed = terms.filter((t) => t.role !== 'unknown');
  const unknown = terms.filter((t) => t.role === 'unknown');
  const neg = pr.negative || [];
  const p = pr.params || {};
  const pct = (v, base = 1) => `${v >= base ? '+' : ''}${Math.round((v / base - 1) * 100)}%`;
  $('metricsNote').textContent = `${placed.length} tag${placed.length === 1 ? '' : 's'}`;
  const chips = placed
    .map(
      (t) => `<div class="metric ${t.role === 'shot' ? 'accent' : ''}">
        <div class="k">${esc(t.role)}</div><div class="v">${esc(t.text)}</div>
        <div class="n">weight ${Number(t.weight).toFixed(2)}</div></div>`
    )
    .join('');
  const shotTxt = p.shot > 0.15 ? 'tight' : p.shot < -0.15 ? 'wide' : 'neutral';
  const tempTxt = p.temp < -0.15 ? 'warm' : p.temp > 0.15 ? 'cool' : 'neutral';
  const params = `<div class="metric accent"><div class="k">shot</div><div class="v">${shotTxt}</div><div class="n">${Number(p.shot || 0).toFixed(2)}</div></div>
    <div class="metric"><div class="k">temperature</div><div class="v">${tempTxt}</div><div class="n">${Number(p.temp || 0).toFixed(2)}</div></div>
    <div class="metric"><div class="k">contrast</div><div class="v">${pct(p.contrast)}</div><div class="n">${Number(p.contrast).toFixed(2)}</div></div>
    <div class="metric"><div class="k">detail</div><div class="v">${pct(p.detail)}</div><div class="n">${Number(p.detail).toFixed(2)}</div></div>`;
  const negLine = neg.length
    ? `<div class="metric"><div class="k">negative</div><div class="v">${neg.length}</div><div class="n">${esc(neg.map((n) => n.text).join(', '))}</div></div>`
    : '';
  const unknownLine = unknown.length
    ? `<div class="metric"><div class="k">unplaced</div><div class="v">${unknown.length}</div><div class="n">${esc(unknown.map((n) => n.text).join(', '))}</div></div>`
    : '';
  // The rubric: what the engine measured on the frame it kept, and whether the
  // correction pass earned its second render.
  let scoreBlock = '';
  if (d.rubric) {
    const r = d.rubric;
    const termsOut = [
      ['contrast', r.contrast],
      ['subject', r.coverage],
      ['edges', r.edge],
      ['colour', r.colour],
      ['balance', r.balance],
      ['light', r.light],
    ]
      .map(
        ([k, v]) => `<div class="metric"><div class="k">${k}</div>
          <div class="v">${Math.round(Number(v) * 100)}</div>
          <div class="bar"><i style="width:${Math.round(Number(v) * 100)}%"></i></div></div>`
      )
      .join('');
    const adj = (d.adjusted || []).length
      ? `<div class="metric"><div class="k">correction</div><div class="v">${d.passes} pass${d.passes === 1 ? '' : 'es'}</div>
          <div class="n">${esc((d.adjusted || []).join(' · '))}</div></div>`
      : `<div class="metric"><div class="k">correction</div><div class="v">kept</div><div class="n">first frame passed</div></div>`;
    scoreBlock = `<div class="rubric-head">Rubric <b>${Math.round(Number(r.total) * 100)}</b><span class="muted"> / 100</span></div>`
      + termsOut + adj;
  }
  $('metrics').innerHTML = (terms.length ? chips + params + negLine + unknownLine : params) + scoreBlock;
}

// ----------------------------------------------------- profile custom -----

function renderProfileCss(css) {
  $('profileCssSlot').textContent = css || '';
}

function applyAudio(name) {
  const wrap = $('profileAudio');
  if (!wrap) return;
  if (!name) {
    wrap.hidden = true;
    $('audioPlayer').removeAttribute('src');
    return;
  }
  wrap.hidden = false;
  $('audioPlayer').src = `/api/media/${encodeURIComponent(name)}`;
  $('audioNote').textContent = name;
}

async function saveProfileCss() {
  try {
    const d = await postJSON('/api/account/profile', { css: $('profileCss').value });
    renderProfileCss(d.css);
    $('cssNote').textContent = 'stylesheet saved';
    setStatus('profile stylesheet saved', 'ok');
  } catch (e) {
    $('cssNote').textContent = String(e.message || e);
  }
}

async function clearProfileCss() {
  $('profileCss').value = '';
  await saveProfileCss();
  $('cssNote').textContent = 'stylesheet cleared';
}

async function uploadAudio(file) {
  if (!file) return;
  if (file.size > 700 * 1024) {
    $('audioNote').textContent = 'that file is over 700 KB';
    return;
  }
  $('audioNote').textContent = 'uploading…';
  const data = await new Promise((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(String(r.result).split(',')[1] || '');
    r.onerror = rej;
    r.readAsDataURL(file);
  });
  try {
    const d = await postJSON('/api/account/audio', { data, mime: file.type || 'audio/mpeg' });
    applyAudio(d.audio);
    $('audioNote').textContent = `attached · ${Math.round(d.bytes / 1024)} KB`;
  } catch (e) {
    $('audioNote').textContent = String(e.message || e);
  }
}

function applyTheme(t) {
  const card = $('profileCard');
  if (!card) return;
  const safe = (v, fallback) =>
    typeof v === 'string' && /^#[0-9a-f]{6}$/i.test(v) ? v : fallback;
  card.style.setProperty('--p-accent', safe(t && t.accent, '#7aa2f7'));
  card.style.setProperty('--p-accent2', safe(t && t.accent2, '#bb9af7'));
  card.style.setProperty('--p-banner', safe(t && t.banner, '#1b1f2e'));
  if (t && t.accent) $('themeAccent').value = t.accent;
  if (t && t.accent2) $('themeAccent2').value = t.accent2;
  if (t && t.banner) $('themeBanner').value = t.banner;
}

async function saveTheme() {
  try {
    await postJSON('/api/account/theme', {
      accent: $('themeAccent').value,
      accent2: $('themeAccent2').value,
      banner: $('themeBanner').value,
    });
    applyTheme({
      accent: $('themeAccent').value,
      accent2: $('themeAccent2').value,
      banner: $('themeBanner').value,
    });
    setStatus('profile colours saved', 'ok');
  } catch (e) {
    showError(`theme: ${e.message || e}`);
  }
}

const profileState = { name: '', images: [], styles: [], tab: 'images', sort: 'new' };

function profileImagesHtml() {
  const q = ($('profileQuery')?.value || '').trim().toLowerCase();
  let items = profileState.images.filter((i) => !q || (i.prompt || '').toLowerCase().includes(q));
  if (profileState.sort === 'old') items = [...items].reverse();
  return items.map(shotCard).join('');
}

function renderProfileImages() {
  const box = $('profileImages');
  if (!box) return;
  box.innerHTML = profileImagesHtml();
  $('profileImagesEmpty').hidden = box.innerHTML.length > 0;
}

function setProfileTab(tab) {
  profileState.tab = tab;
  document.querySelectorAll('#profileTabs button').forEach((b) => b.classList.toggle('on', b.dataset.ptab === tab));
  $('profileImages').hidden = tab !== 'images';
  document.querySelector('.profile-search').hidden = tab !== 'images';
  $('profileImagesEmpty').hidden = tab !== 'images' || $('profileImages').innerHTML.length > 0;
  $('profileStylesPanel').hidden = tab !== 'styles';
  $('profileAbout').hidden = tab !== 'about';
}

async function loadProfile(name) {
  const who = (name || '').trim();
  if (!who) {
    $('profileName').textContent = acct.signedIn ? acct.name : 'signed out';
    $('profileRole').textContent = acct.signedIn ? acct.role || 'member' : 'guest';
    $('profileHandle').textContent = '';
    $('profileAvatar').textContent = acct.signedIn ? acct.name[0].toUpperCase() : '?';
    $('profileMeta').textContent = 'Sign in to keep images, publish styles and follow people.';
    $('profileFollowing').textContent = '0';
    $('profileFollowers').textContent = '0';
    $('profileSince').textContent = '—';
    $('profileImages').innerHTML = '';
    $('profileImagesEmpty').hidden = false;
    $('profileStyles').innerHTML = '';
    $('profileStyleCount').textContent = '0';
    $('profilePublic').hidden = true;
    renderProfileCss('');
    applyAudio('');
    $('customPanel').hidden = true;
    $('btnFollow').hidden = true;
    currentProfile = '';
    profileState.images = [];
    profileState.styles = [];
    return;
  }
  try {
    const d = await (await fetch(`/api/profile/${encodeURIComponent(who)}`)).json();
    if (!d.ok) throw new Error(d.error || 'not found');
    const p = d.profile;
    $('profileName').textContent = p.name;
    $('profileRole').textContent = p.role;
    $('profileRole').className = `role-badge ${p.role}`;
    $('profileAvatar').textContent = p.name[0].toUpperCase();
    $('profilePublic').hidden = false;
    $('profilePublic').href = `#profile`;
    $('profileFollowing').textContent = p.following || 0;
    $('profileFollowers').textContent = p.followers || 0;
    const joined = p.created ? new Date(p.created) : null;
    $('profileSince').textContent =
      'Member Since ' +
      (joined && !Number.isNaN(joined.getTime())
        ? joined.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })
        : '—');
    $('profileMeta').textContent =
      `${p.threads || 0} forum thread${p.threads === 1 ? '' : 's'} · ${p.style_count || 0} published style${p.style_count === 1 ? '' : 's'}` +
      (p.withheld ? ' · posting withheld pending review' : '');

    applyTheme(p.theme);
    renderProfileCss(p.css);
    applyAudio(p.audio);
    currentProfile = p.name;

    $('btnFollow').hidden = !acct.signedIn || acct.name.toLowerCase() === p.name.toLowerCase();
    $('btnFollow').textContent = p.is_following ? 'Following' : 'Follow';
    $('btnFollow').classList.toggle('primary', !p.is_following);
    $('btnFollow').classList.toggle('soft', !!p.is_following);

    const own = acct.signedIn && acct.name.toLowerCase() === p.name.toLowerCase();
    $('themeEditor').hidden = !own;
    $('customPanel').hidden = !own;
    $('btnEditProfile').hidden = !own;
    if (own) $('profileCss').value = p.css || '';

    profileState.name = p.name;
    profileState.images = p.images || [];
    profileState.styles = p.styles || [];
    renderProfileImages();
    setProfileTab(profileState.tab);

    const styles = profileState.styles;
    $('profileStyleCount').textContent = String(styles.length);
    $('profileStyles').innerHTML = styles.length
      ? styles.map((s) => feedCard({ ...s, author: p.name })).join('')
      : '<p class="meta">nothing published yet</p>';
  } catch (e) {
    $('profileMeta').textContent = `profile: ${e.message || e}`;
  }
}

async function publishStyle() {
  try {
    const name = state.styleName || state.style || 'untitled';
    const d = await postJSON('/api/aai/publish', {
      name: String(name).replace(/[-_]/g, ' '),
      palette: paletteFor(String(state.style)).map((c) => {
        // convert the generated hsl to hex so the server can validate it
        const el = document.createElement('i');
        el.style.color = c;
        document.body.appendChild(el);
        const rgb = getComputedStyle(el).color.match(/\d+/g).map(Number);
        el.remove();
        return '#' + rgb.map((v) => v.toString(16).padStart(2, '0')).join('');
      }),
      tags: ['published'],
      note: 'published from the studio',
    });
    setStatus(`published ${d.id} — durable`, 'ok');
    feedLoaded = false;
    loadFeed(true);
  } catch (e) {
    showError(`publish: ${e.message || e}`);
  }
}

// -------------------------------------------------------------- google ----

const GOOGLE_CLIENT_ID =
  '198124295918-t19c1slcub6s747njf6bvd3treqdha12.apps.googleusercontent.com';

function googleSignIn() {
  if (!window.google || !google.accounts) {
    showError('Google sign-in script did not load — check the network or an ad blocker');
    return;
  }
  google.accounts.id.initialize({
    client_id: GOOGLE_CLIENT_ID,
    callback: async (res) => {
      try {
        const d = await postJSON('/api/auth/google', { credential: res.credential });
        $('acctNote').textContent = d.notice || 'signed in';
        refreshAccount();
      } catch (e) {
        $('acctNote').textContent = `google: ${e.message || e}`;
      }
    },
  });
  google.accounts.id.prompt();
}

async function aaiRemember() {
  try {
    const text = $('aaiOut').value.trim();
    if (!text) return showError('run a learner first, then remember its result');
    const d = await postJSON('/api/aai/remember', {
      kind: 'note',
      body: { text, at: new Date().toISOString() },
    });
    await aaiStoreStats();
    setStatus(`remembered ${d.id} — durable`);
  } catch (e) {
    showError(`remember: ${e.message || e}`);
  }
}

async function aaiStoreStats() {
  try {
    const d = await (await fetch('/api/aai/library')).json();
    $('aaiStore').textContent = `store: ${d.store.records} records · ${d.store.bytes} B · ${d.store.rejected_lines} rejected`;
  } catch {
    $('aaiStore').textContent = 'store: unavailable';
  }
}

// ----------------------------------------------------------- community ---

const acct = { signedIn: false, name: '', moderator: false, adult: false, withheld: false };

async function refreshAccount() {
  try {
    const r = await fetch('/api/account');
    const d = await r.json();
    acct.signedIn = !!d.signed_in;
    acct.name = d.name || '';
    acct.moderator = !!d.moderator;
    acct.role = d.role || '';
    acct.adult = !!d.adult;
    acct.withheld = !!d.withheld;
  } catch {
    acct.signedIn = false;
  }
  $('acctName').textContent = acct.signedIn ? acct.name : 'nobody';
  const role = acct.role || (acct.signedIn ? 'member' : 'guest');
  $('railName').textContent = acct.signedIn ? acct.name : 'signed out';
  $('railRole').textContent = role;
  $('railAvatar').textContent = acct.signedIn ? acct.name[0].toUpperCase() : '?';
  if ($('acctHandle')) $('acctHandle').textContent = acct.signedIn ? acct.name : 'not signed in';
  if ($('acctAvatar')) $('acctAvatar').textContent = acct.signedIn ? acct.name[0].toUpperCase() : '?';
  $('btnAccountTop').textContent = acct.signedIn ? acct.name : 'sign in';
  $('themeEditor').hidden = !acct.signedIn;
  $('profileRole').textContent = role;
  $('profileRole').className = `role-badge ${role}`;
  if ($('view-profile').classList.contains('on')) loadProfile(acct.signedIn ? acct.name : '');
  $('btnAccount').textContent = acct.signedIn ? 'switch account' : 'Continue';
  $('btnLogout').hidden = !acct.signedIn;
  $('btnAdult').hidden = !acct.signedIn;
  $('btnAdult').textContent = `adult flag: ${acct.adult ? 'on' : 'off'}`;
  if (acct.withheld) $('acctNote').textContent = 'posting withheld pending a moderator review — you can appeal in your thread';
  loadThreads();
  if (acct.signedIn) loadNotices();
  else paintBadges(0);
}

// The old flow used window.prompt(), which the preview iframe blocks — the
// button appeared dead. Everything is in the document now.
function openAuth() {
  $('authModal').hidden = false;
  $('keyReveal').hidden = true;
  $('acctKeyInput').value = '';
  $('acctNote').textContent = acct.signedIn
    ? `signed in as ${acct.name} (${acct.role || 'member'})`
    : 'creating a new account signs you in immediately';
  document.body.classList.add('modal-open');
  setTimeout(() => $('acctNameInput').focus(), 30);
}

function closeAuth() {
  $('authModal').hidden = true;
  document.body.classList.remove('modal-open');
}

function authNote(msg, bad) {
  $('acctNote').textContent = msg;
  $('acctNote').classList.toggle('bad', !!bad);
}

async function authContinue() {
  const name = $('acctNameInput').value.trim();
  const key = $('acctKeyInput').value.trim();
  if (name.length < 2) return authNote('pick a name with at least two characters', true);
  const btn = $('btnAccount');
  btn.disabled = true;
  try {
    if (key) {
      await postJSON('/api/account/login', { name, key });
      await refreshAccount();
      authNote(`signed in as ${name}`);
      closeAuth();
    } else {
      const d = await postJSON('/api/account/create', { name });
      $('acctKey').textContent = d.key;
      $('acctKeyInput').value = d.key;
      $('keyReveal').hidden = false;
      authNote(
        d.role === 'owner'
          ? 'account created — you are the owner of this install'
          : 'account created'
      );
      await refreshAccount();
    }
  } catch (e) {
    authNote(String(e.message || e), true);
  } finally {
    btn.disabled = false;
  }
}

async function copyKey() {
  const text = $('acctKey').textContent;
  try {
    await navigator.clipboard.writeText(text);
    $('btnCopyKey').textContent = 'copied';
    setTimeout(() => ($('btnCopyKey').textContent = 'copy key'), 1500);
  } catch {
    const r = document.createRange();
    r.selectNodeContents($('acctKey'));
    const s = getSelection();
    s.removeAllRanges();
    s.addRange(r);
    $('btnCopyKey').textContent = 'selected — copy it';
  }
}

function newAccessKey() {
  openAuth();
}

async function signIn(name, key) {
  try {
    await postJSON('/api/account/login', { name, key });
    await refreshAccount();
    setStatus(`signed in as ${acct.name}`);
  } catch (e) {
    showError(`sign in: ${e.message || e}`);
  }
}

async function loadThreads() {
  const wrap = $('threadList');
  try {
    const r = await fetch('/api/forum');
    const d = await r.json();
    const list = d.threads || [];
    wrap.innerHTML = list.length
      ? list
          .map(
            (t) =>
              `<button class="imp-btn" data-thread="${t.id}" title="${t.title}">${t.title}<small>${t.author} · ${t.replies} replies${t.nsfw ? ' · mature' : ''}</small></button>`
          )
          .join('')
      : '<span class="mk-prompt out">no threads yet</span>';
  } catch {
    wrap.innerHTML = '<span class="mk-prompt out">forum unavailable</span>';
  }
}

async function postThread() {
  if (!acct.signedIn) return showError('sign in to post');
  try {
    const d = await postJSON('/api/forum', {
      title: $('thTitle').value,
      body: $('thBody').value,
      nsfw: $('thNsfw').checked,
    });
    $('thTitle').value = '';
    $('thBody').value = '';
    $('threadNote').textContent = `posted ${d.id}`;
    loadThreads();
  } catch (e) {
    showError(`post: ${e.message || e}`);
  }
}

async function composePrompt() {
  try {
    const d = await postJSON('/api/prompt/compose', {
      subject: $('cpSubject').value,
      shot: $('cpShot').value,
      light: $('cpLight').value,
      palette: $('cpPalette').value,
      extra: $('cpExtra').value,
    });
    $('cpOut').value = `${d.prose}\n\n-- tags --\n${d.tags}\n\n-- negative --\n${d.negative}`;
    $('cpNote').textContent = d.note;
  } catch (e) {
    showError(`compose: ${e.message || e}`);
  }
}

// ------------------------------------------------------- imported styles --

function renderImported() {
  const wrap = $('styleImported');
  wrap.innerHTML = state.imported
    .map(
      (s, i) =>
        `<button class="imp-btn${i === state.imported.findIndex((x) => x.origin === state.styleFile) ? ' on' : ''}" data-imported="${i}" title="${s.name} — ${s.license}">
           ${s.name}<small>${s.bytes} B · ${s.license}</small>
         </button>`
    )
    .join('');
  $('importNote').textContent = state.imported.length
    ? `${state.imported.length} imported · click to apply, save to share`
    : 'no imported styles yet';
  $('btnSaveStyle').disabled = !state.styleFile;
}

function applyImported(i) {
  const s = state.imported[i];
  if (!s) return;
  state.styleFile = s.origin;
  state.style = 'stylecopy';
  [...$('styleGrid').children].forEach((c) => c.classList.remove('on'));
  renderImported();
  $('tbFile').textContent = s.name;
  setStatus(`${s.name} · baked style applied`);
}

async function importStyle(file) {
  try {
    setStatus(`reading ${file.name || 'file'}…`, 'busy');
    const dataUrl = await readFile(file);
    const data = await postJSON('/api/style/import', {
      file: stripPrefix(dataUrl),
      filename: file.name || '',
    });

    if (data.action === 'lora') {
      const l = data.lora || {};
      $('importNote').textContent =
        `lora read: ${l.tensors} tensors, rank ${l.rank ?? '?'}, base ${l.base_model || 'unknown'} — ` +
        'weights cannot become a style; drop a preview image to bake one';
      setStatus('lora header read — import a preview image next');
      return;
    }

    if (data.action === 'recognised' && data.file && data.file.kind !== 'style') {
      $('importNote').textContent = `${data.file.product} — a picture, not a style`;
      setStatus('that file is an image, not a style');
      return;
    }

    const m = data.manifest || {};
    const name = m.name || 'imported style';
    state.imported.unshift({
      origin: data.origin,
      name,
      bytes: data.bytes || 0,
      license: m.commercial ? 'commercial ok' : m.attribution ? 'attribution' : 'open',
    });
    state.imported = state.imported.slice(0, 12);
    applyImported(0);
    clearError();
  } catch (e) {
    showError(`import failed: ${e.message || e}`);
  }
}

function saveStyle() {
  if (!state.styleFile) return;
  const bin = atob(state.styleFile);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  const url = URL.createObjectURL(new Blob([bytes], { type: 'application/octet-stream' }));
  const a = document.createElement('a');
  const s = state.imported.find((x) => x.origin === state.styleFile);
  a.href = url;
  a.download = `${(s ? s.name : 'style').replace(/[^\w.-]+/g, '-')}.origin`;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 4000);
}

function wireKeys() {
  window.addEventListener('keydown', (e) => {
    const t = e.target;
    if (t && (t.tagName === 'INPUT' || t.tagName === 'SELECT' || t.tagName === 'TEXTAREA')) return;
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const k = e.key;
    if (k >= '1' && k <= '8') {
      selectStyle(STYLES[Number(k) - 1][0]);
      e.preventDefault();
    } else if (k === 'r' || k === 'R') {
      run();
    } else if (k === 'b' || k === 'B') {
      benchmark();
    } else if (k === 'e' || k === 'E') {
      expandCanvas();
    } else if (k === 'd' || k === 'D') {
      download();
    } else if (k === ' ') {
      const on = $('splitOn');
      on.checked = !on.checked;
      on.dispatchEvent(new Event('change'));
      e.preventDefault();
    } else if (k === '0') {
      setZoom('fit');
    } else if (k === '`') {
      toggleConsole();
      e.preventDefault();
    } else if (k === '?' || (k === '/' && e.shiftKey)) {
      toggleConsole(true);
      execCommand('help');
    }
  });
}

async function shareProfile() {
  const who = profileState.name || (acct.signedIn ? acct.name : '');
  const url = `${location.origin}/#profile`;
  try {
    await navigator.clipboard.writeText(who ? `${who} on ORIGIN — ${url}` : url);
    setStatus('profile link copied', 'ok');
  } catch {
    setStatus(url);
  }
}

function boot() {
  $('styleGrid').innerHTML = STYLES.map(
    ([id, note]) =>
      `<button class="style-btn${id === state.style ? ' on' : ''}" data-style="${id}" title="${note}">
         ${id}<small>${note}</small>
       </button>`
  ).join('');

  on('styleGrid', 'click', (e) => {
    const b = e.target.closest('[data-style]');
    if (b) selectStyle(b.dataset.style);
  });

  on('strength', 'input', (e) => {
    state.strength = Number(e.target.value);
    $('valStrength').textContent = state.strength.toFixed(2);
    $('strengthFill').style.width = state.strength * 100 + '%';
  });
  on('maxEdge', 'change', (e) => {
    state.maxEdge = Number(e.target.value);
    $('valEdge').textContent = state.maxEdge ? state.maxEdge + ' px' : 'native';
  });

  on('btnOpen', 'click', () => pickFile(setSource));
  on('btnImportStyle', 'click', () => pickFile(importStyle));
  on('btnSaveStyle', 'click', saveStyle);
  on('styleImported', 'click', (e) => {
    const b = e.target.closest('[data-imported]');
    if (b) applyImported(Number(b.dataset.imported));
  });
  renderImported();
  const btnSample = $('btnSample');
  if (btnSample) btnSample.addEventListener('click', loadSample);

  on('btnAccount', 'click', authContinue);
  on('btnLogout', 'click', async () => {
    await fetch('/api/account/logout', { method: 'POST' });
    refreshAccount();
  });
  on('btnAdult', 'click', async () => {
    await postJSON('/api/account/adult', { adult: !acct.adult });
    refreshAccount();
  });
  on('btnThread', 'click', postThread);
  on('btnCompose', 'click', composePrompt);
  on('btnAaiQuotient', 'click', aaiQuotient);
  on('btnAaiAcquire', 'click', aaiAcquire);
  on('btnAaiRemember', 'click', aaiRemember);
  on('btnGoogle', 'click', googleSignIn);
  aaiStoreStats();

  // ---- shell navigation ----
  document.querySelectorAll('[data-view]').forEach((b) =>
    b.addEventListener('click', () => setView(b.dataset.view))
  );
  on('btnMenu', 'click', () => $('rail').classList.toggle('open'));
  on('railWho', 'click', () =>
    acct.signedIn ? setView('profile') : openAuth()
  );
  on('btnAccountTop', 'click', () =>
    acct.signedIn ? setView('profile') : openAuth()
  );
  on('btnManage', 'click', openAuth);
  on('btnBell', 'click', () => setView('notices'));
  on('btnReadAll', 'click', markNoticesRead);
  on('btnPostNotice', 'click', postNotice);
  on('btnNewImage', 'click', () => setView('studio'));
  on('btnShare', 'click', shareProfile);
  on('profileQuery', 'input', renderProfileImages);
  on('btnProfileSort', 'click', () => {
    profileState.sort = profileState.sort === 'new' ? 'old' : 'new';
    renderProfileImages();
  });
  document.querySelectorAll('#profileTabs button').forEach((b) =>
    b.addEventListener('click', () => setProfileTab(b.dataset.ptab))
  );
  on('noticesList', 'click', (e) => {
    const n = e.target.closest('[data-link]');
    if (!n || !n.dataset.link) return;
    const link = n.dataset.link.replace('#', '');
    if (views.includes(link)) setView(link);
  });
  on('galleryGrid', 'click', (e) => {
    const shot = e.target.closest('[data-shot]');
    if (!shot) return;
    $('imgAfter').src = shot.dataset.shot;
    $('afterWrap').hidden = false;
    $('imgBefore').hidden = true;
    $('stage').classList.remove('empty');
    $('btnDownload').hidden = false;
    setView('studio');
  });
  on('profileImages', 'click', (e) => {
    const shot = e.target.closest('[data-shot]');
    if (!shot) return;
    $('imgAfter').src = shot.dataset.shot;
    $('afterWrap').hidden = false;
    $('imgBefore').hidden = true;
    $('stage').classList.remove('empty');
    $('btnDownload').hidden = false;
    setView('studio');
  });
  on('authClose', 'click', closeAuth);
  on('btnCopyKey', 'click', copyKey);
  on('btnKeyDone', 'click', closeAuth);
  on('authModal', 'click', (e) => {
    if (e.target === $('authModal')) closeAuth();
  });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && !$('authModal').hidden) closeAuth();
  });
  ['acctNameInput', 'acctKeyInput'].forEach((id) =>
    $(id).addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        authContinue();
      }
    })
  );
  on('btnImagine', 'click', imagine);
  document.querySelectorAll('[data-prompt]').forEach((b) =>
    b.addEventListener('click', () => {
      $('imaginePrompt').value = b.dataset.prompt;
      $('imaginePrompt').focus();
    })
  );
  on('imaginePrompt', 'keydown', (e) => {
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      imagine();
    }
  });
  on('btnSaveCss', 'click', saveProfileCss);
  on('btnClearCss', 'click', clearProfileCss);
  on('audioFile', 'change', (e) => uploadAudio(e.target.files[0]));
  on('btnFeedMore', 'click', () => loadFeed(false));
  document.querySelectorAll('[data-sort]').forEach((b) =>
    b.addEventListener('click', () => {
      document.querySelectorAll('[data-sort]').forEach((x) => x.classList.toggle('on', x === b));
      feedState.sort = b.dataset.sort;
      loadFeed(true);
    })
  );
  on('q', 'input', () => {
    if (!$('view-feed').classList.contains('on')) {
      setView('feed');
      if (!feedLoaded) loadFeed(true);
    }
    renderFeed();
  });
  on('btnPublish', 'click', publishStyle);
  on('btnSaveTheme', 'click', saveTheme);
  document.querySelectorAll('#modeSeg button').forEach((b) =>
    b.addEventListener('click', () => setMode(b.dataset.mode))
  );
  on('photoFile', 'change', (e) => {
    pickPhoto(e.target.files[0]);
    e.target.value = '';
  });
  $('dropSrc').addEventListener('click', () => $('photoFile').click());
  $('dropSrc').addEventListener('dragover', (e) => {
    e.preventDefault();
    $('dropSrc').classList.add('drag');
  });
  $('dropSrc').addEventListener('dragleave', () => $('dropSrc').classList.remove('drag'));
  $('dropSrc').addEventListener('drop', (e) => {
    e.preventDefault();
    $('dropSrc').classList.remove('drag');
    pickPhoto(e.dataTransfer.files[0]);
  });
  on('dropLora', 'click', () => $('loraFile').click());
  on('loraFile', 'change', (e) => {
    importLoraFile(e.target.files[0]);
    e.target.value = '';
  });
  on('btnFollow', 'click', toggleFollow);
  on('btnEditProfile', 'click', () =>
    acct.signedIn ? setView('community') : showError('sign in first')
  );
  window.addEventListener('hashchange', () => setView(location.hash.slice(1) || 'studio'));
  setMode('prompt');
  setView(location.hash.slice(1) || 'studio');
  refreshAccount();

  on('btnRun', 'click', run);
  on('btnBench', 'click', benchmark);
  on('btnExpand', 'click', () => expandCanvas());
  on('btnDownload', 'click', download);
  on('errorClose', 'click', clearError);

  on('history', 'click', (e) => {
    const b = e.target.closest('[data-i]');
    if (!b) return;
    const h = state.history[Number(b.dataset.i)];
    if (!h) return;
    $('imgAfter').src = h.url;
    $('afterWrap').hidden = false;
    $('splitter').hidden = !$('splitOn').checked;
    $('btnDownload').hidden = false;
    state.result = { b64: h.url.split(',')[1], metrics: h.m };
    renderMetrics(h.m);
    [...$('history').children].forEach((c) => c.classList.toggle('on', c === b));
  });

  wireSplitter();
  wireZoom();
  wireConsole();
  wirePanes();
  wireKeys();
  on('btnTrainStart', 'click', () => trainerAction('start'));
  on('btnTrainPause', 'click', () => trainerAction('stop'));

  health();
  startUptime();
  trainerStatus();
  setInterval(trainerStatus, 5000);
  renderHistory();

  window.addEventListener('paste', (e) => {
    const item = [...(e.clipboardData?.items || [])].find((i) => i.type.startsWith('image/'));
    if (item) {
      const f = item.getAsFile();
      if (f) setSource(f);
    }
  });

  // The boot veil is chrome, not content: it must never be able to sit over the
  // app and swallow clicks.
  const veil = $('boot');
  if (veil) {
    veil.classList.add('done');
    setTimeout(() => veil.remove(), 420);
  }
}

window.addEventListener('error', (e) => {
  try { showError(`script: ${e.message}`); } catch { /* nothing to show it in */ }
});
if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
else boot();
