'use strict';

// herdr-rtui VS Code extension, sidebar + commands (refs #620, #626)
// plus universal mods slice A (refs #673): Mods view renders the
// backend snapshot mods[] badge/state/commands; opening a mod goes
// through the protocol, no mod logic lives in this client.
//
// Plain JavaScript, zero runtime dependencies, no build step. It talks
// to `herdr-rtui --headless` over its owner-only Unix socket using the
// JSON-lines protocol v1 (hello / snapshot / snapshot.invalidated /
// notify, plus the additive command verbs focus / space / ask / send /
// handover / open-terminal). Clicking a pane focuses it through the
// protocol; palette, tree-context, editor and Explorer commands ask an
// agent, send text / a selection / a file path, switch space, request
// or release handover, and open a terminal. Still an internal .vsix;
// the VS Code GUI path is UNVERIFIED until run in a real editor (the
// client half is unit tested with a fake socket server).
//
// The client half (HeadlessClient) does not need VS Code and is unit
// tested with a fake socket server; `vscode` is required lazily so the
// module loads under plain Node.

const net = require('net');
const os = require('os');
const path = require('path');

let vscode = null;
try {
  // eslint-disable-next-line global-require
  vscode = require('vscode');
} catch (_) {
  vscode = null; // plain Node (tests / evidence harness)
}

const PROTOCOL_VERSION = 1;
const CAPABILITIES = [
  'snapshot', 'events', 'notify',
  'focus', 'ask', 'send', 'handover', 'space', 'open-terminal', 'mods', 'panel',
];

/**
 * Default headless socket path, mirroring the server and
 * scripts/headless-test-client.py:
 *   $XDG_RUNTIME_DIR/herdr-rtui/<session>.sock
 *   else ${XDG_STATE_HOME:-~/.local/state}/herdr-rtui/<session>.sock
 */
function defaultSocketPath(session, env) {
  const e = env || process.env;
  const name = String(session || 'default').trim() || 'default';
  if (e.XDG_RUNTIME_DIR) {
    return path.join(e.XDG_RUNTIME_DIR, 'herdr-rtui', name + '.sock');
  }
  const state = e.XDG_STATE_HOME
    || path.join(e.HOME || os.homedir(), '.local', 'state');
  return path.join(state, 'herdr-rtui', name + '.sock');
}

/** Codicon name for a pane status. Unknown/absent stays a plain circle. */
function statusIconName(status) {
  switch (status) {
    case 'blocked': return 'warning';
    case 'working': return 'sync';
    case 'idle':
    case 'done': return 'pass';
    case 'error': return 'error';
    default: return 'circle-outline';
  }
}

/**
 * Group a snapshot into spaces with their panes. Panes whose space id
 * is not in the spaces list land in a synthetic trailing group rather
 * than disappearing. Pure function, exported for tests.
 */
function buildTree(snapshot) {
  const spaces = (snapshot && snapshot.spaces) || [];
  const panes = (snapshot && snapshot.panes) || [];
  const byId = new Map();
  const roots = spaces.map((space) => {
    const node = { space, panes: [] };
    byId.set(space.id, node);
    return node;
  });
  let orphans = null;
  for (const pane of panes) {
    const node = byId.get(pane.space);
    if (node) {
      node.panes.push(pane);
    } else {
      if (!orphans) {
        orphans = {
          space: { id: '__orphans__', label: '(unknown space)', machine: null },
          panes: [],
        };
        roots.push(orphans);
      }
      orphans.panes.push(pane);
    }
  }
  return roots;
}

function blockedCount(snapshot) {
  const panes = (snapshot && snapshot.panes) || [];
  return panes.filter((p) => p.status === 'blocked').length;
}

/** Mods from a snapshot, pinned first then label. Pure; exported. */
function buildModRows(snapshot) {
  const mods = ((snapshot && snapshot.mods) || []).slice();
  const pinned = (m) => ((m.state || []).includes('pinned') ? 0 : 1);
  mods.sort((a, b) => pinned(a) - pinned(b)
    || String(a.label || a.name).localeCompare(String(b.label || b.name)));
  return mods;
}

/** Badge/state description for a mod row. Pure; exported. */
function modDescription(mod) {
  const parts = [];
  if (mod.badge) parts.push(mod.badge);
  for (const state of mod.state || []) parts.push(state);
  // Project mods (refs #686): trust + project dir ride
  // the row; state already names trust, dir disambiguates.
  if (mod.trust && !(mod.state || []).includes(mod.trust)) {
    parts.push(mod.trust);
  }
  if (mod.dir) parts.push(mod.dir);
  if (mod.error) parts.push(mod.error);
  return parts.join(' · ');
}

/** Protocol ref for one mod: name + project dir. Pure. */
function modRef(name) {
  if (name && typeof name === 'object') {
    return name.dir
      ? { mod: name.name, dir: name.dir }
      : { mod: name.name };
  }
  return { mod: name };
}

function isAgentPane(pane) {
  return !!(pane && pane.agent && pane.agent.kind);
}

/**
 * Order panes for a quick pick: agents first (they are who ask/send
 * usually targets), blocked before the rest within each group (a
 * blocked agent is the one waiting on you), then by label/address.
 * Pure, does not mutate its input; exported for tests.
 */
function sortPanesForPick(panes) {
  return (panes || []).slice().sort((a, b) => {
    const agent = (isAgentPane(a) ? 0 : 1) - (isAgentPane(b) ? 0 : 1);
    if (agent) return agent;
    const blocked = (a.status === 'blocked' ? 0 : 1) - (b.status === 'blocked' ? 0 : 1);
    if (blocked) return blocked;
    const label = String(a.label || a.address || '')
      .localeCompare(String(b.label || b.address || ''));
    if (label) return label;
    return String(a.address || '').localeCompare(String(b.address || ''));
  });
}

/**
 * Payload for `send` kind "selection": the file path, the selected
 * text itself, and the 1-based inclusive line range. Pure; exported
 * for tests. The caller adds `pane`.
 */
function buildSelectionPayload(filePath, text, range) {
  return {
    kind: 'selection',
    path: filePath,
    text,
    range: {
      start: range ? range.start : undefined,
      end: range ? range.end : undefined,
    },
  };
}

/** Pane argument as an address: accepts a string or a pane object. */
function paneAddress(pane) {
  if (pane == null) return pane;
  return typeof pane === 'string' ? pane : pane.address;
}

/** Escape mod text for the panel webview. Pure; exported. */
function escapeHtml(s) {
  return String(s == null ? '' : s)
    .replace(/&/g, '&amp;').replace(/</g, '&lt;')
    .replace(/>/g, '&gt;').replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

/**
 * Panel webview HTML (refs #673 B1+B2): renders the
 * backend declarative tree rows — text, buttons, inputs,
 * images, canvas shapes (inline SVG), nested groups,
 * read-only pty snapshots. All mod text escaped, no mod JS
 * runs here; button clicks post {type:'panel-action',id}
 * and input submits post {type:'panel-input',id,value} to
 * the extension, which forwards over the protocol. Image
 * src is accepted only as a data: URI (backend-capped);
 * anything else renders as alt text. CSP: inline
 * style/script only with the given nonce, img-src data:.
 * Pure; exported for tests.
 */
/**
 * Canvas row -> inline SVG (refs #686): shapes arrive
 * validated/transformed from the backend, and are
 * re-validated here (defence in depth) — only finite
 * clamped numbers and allowlisted colors reach the
 * markup, no mod strings, no mod JS. Over the shape/
 * point caps renders an honest note, never a partial
 * drawing. Pure; exported for tests.
 */
function panelCanvasHtml(row) {
  const shapes = Array.isArray(row.shapes) ? row.shapes : [];
  const viewW = Math.max(1, Math.min(1000, Number(row.view_w) || 160));
  const viewH = Math.max(1, Math.min(1000, Number(row.view_h) || 100));
  let points = 0;
  for (const s of shapes) {
    if (s && Array.isArray(s.points)) points += s.points.length;
    if (s && Array.isArray(s.subpaths)) {
      for (const sub of s.subpaths) {
        if (Array.isArray(sub)) points += sub.length;
      }
    }
  }
  const title = row.title
    ? '<p class="bold">' + escapeHtml(row.title) + '</p>' : '';
  if (shapes.length > 512 || points > 8192) {
    return title + '<p class="dim">canvas over the panel cap ('
      + shapes.length + ' shapes / ' + points
      + ' points); open the mod in the TUI dock</p>';
  }
  const num = (v, max) => {
    const n = Number(v);
    return Number.isFinite(n)
      ? Math.round(Math.max(0, Math.min(max, n)) * 100) / 100 : 0;
  };
  const color = (v) => {
    const s = String(v == null ? '' : v).trim().toLowerCase();
    if (/^#[0-9a-f]{3}$/.test(s) || /^#[0-9a-f]{6}$/.test(s)) return s;
    const named = {
      black: '#000000', white: '#ffffff', red: '#ff0000',
      green: '#008000', blue: '#0000ff', yellow: '#ffff00',
      cyan: '#00ffff', magenta: '#ff00ff', gray: '#808080',
      grey: '#808080', orange: '#ffa500', purple: '#800080',
      pink: '#ffc0cb',
    };
    return named[s] || 'currentColor';
  };
  const width = (v) => {
    const n = Number(v);
    return Number.isFinite(n) && n > 0
      ? Math.round(Math.min(24, Math.max(0.5, n)) * 100) / 100 : 1.2;
  };
  const pt = (p) => num(p && p[0], viewW) + ' ' + num(p && p[1], viewH);
  let body = '';
  const bg = color(row.bg);
  if (bg !== 'currentColor') {
    body += '<rect width="' + viewW + '" height="' + viewH
      + '" fill="' + bg + '"/>';
  }
  for (const s of shapes) {
    if (!s || typeof s !== 'object') continue;
    const fg = color(s.fg);
    if (s.type === 'line') {
      body += '<line x1="' + num(s.x1, viewW) + '" y1="'
        + num(s.y1, viewH) + '" x2="' + num(s.x2, viewW)
        + '" y2="' + num(s.y2, viewH) + '" stroke="' + fg
        + '" stroke-width="' + width(s.width)
        + '" stroke-linecap="round"/>';
    } else if (s.type === 'circle') {
      body += '<circle cx="' + num(s.cx, viewW) + '" cy="'
        + num(s.cy, viewH) + '" r="'
        + num(s.r, Math.max(viewW, viewH))
        + '" fill="none" stroke="' + fg
        + '" stroke-width="' + width(s.width) + '"/>';
    } else if (s.type === 'rect') {
      body += '<rect x="' + num(s.x, viewW) + '" y="'
        + num(s.y, viewH) + '" width="' + num(s.w, viewW)
        + '" height="' + num(s.h, viewH)
        + '" fill="none" stroke="' + fg
        + '" stroke-width="' + width(s.width) + '"/>';
    } else if (s.type === 'points' && Array.isArray(s.points)) {
      for (const p of s.points) {
        body += '<circle cx="' + num(p && p[0], viewW)
          + '" cy="' + num(p && p[1], viewH)
          + '" r="1" fill="' + fg + '"/>';
      }
    } else if (s.type === 'path' && Array.isArray(s.subpaths)) {
      let d = '';
      for (const sub of s.subpaths) {
        if (!Array.isArray(sub) || !sub.length) continue;
        d += 'M' + sub.map(pt).join('L');
        if (s.closed || s.fill) d += 'Z';
      }
      if (!d) continue;
      body += s.fill
        ? '<path d="' + d + '" fill="' + fg
          + '" fill-rule="evenodd"/>'
        : '<path d="' + d + '" fill="none" stroke="' + fg
          + '" stroke-width="' + width(s.width)
          + '" stroke-linecap="round" stroke-linejoin="round"/>';
    }
  }
  const dropped = Number(row.dropped) > 0
    ? '<p class="dim">' + Math.floor(Number(row.dropped))
      + ' canvas shape(s) not on the panel wire</p>' : '';
  return title + '<svg class="canvas" viewBox="0 0 ' + viewW
    + ' ' + viewH + '" role="img" aria-label="'
    + escapeHtml(row.title || 'canvas') + '">' + body
    + '</svg>' + dropped;
}

function panelRowHtml(row) {
  if (!row || typeof row !== 'object') return '';
  if (row.kind === 'group') {
    const inner = (row.rows || []).map(panelRowHtml).join('\n');
    const label = row.label
      ? '<p class="bold">' + escapeHtml(row.label) + '</p>' : '';
    const cls = row.layout === 'row' ? 'group row' : 'group';
    return '<section class="' + cls + '">' + label + inner
      + '</section>';
  }
  if (row.kind === 'button') {
    const cls = row.active ? ' class="active"' : '';
    const dis = row.disabled ? ' disabled' : '';
    return '<button data-id="' + escapeHtml(row.id) + '"' + cls + dis
      + '>' + escapeHtml(row.label) + '</button>';
  }
  if (row.kind === 'input') {
    const id = escapeHtml(row.id);
    const ph = row.placeholder
      ? ' placeholder="' + escapeHtml(row.placeholder) + '"' : '';
    const field = row.multiline
      ? '<textarea data-input="' + id + '" rows="'
        + Math.max(1, Math.min(20, row.rows || 3)) + '"' + ph + '>'
        + escapeHtml(row.value) + '</textarea>'
      : '<input data-input="' + id + '" type="text" value="'
        + escapeHtml(row.value) + '"' + ph + '>';
    return '<div class="field">' + field
      + '<button data-submit="' + id + '">Submit</button></div>';
  }
  if (row.kind === 'image') {
    const src = typeof row.src === 'string'
      && row.src.startsWith('data:image/') ? row.src : '';
    if (!src) {
      return '<p class="dim">' + escapeHtml(row.alt || 'image')
        + '</p>';
    }
    return '<img src="' + escapeHtml(src) + '" alt="'
      + escapeHtml(row.alt || '') + '">';
  }
  if (row.kind === 'canvas') return panelCanvasHtml(row);
  if (row.kind === 'flowchart') {
    // Declarative nodes/edges (refs #690): painting them
    // here is #686; until then honest text, never blank.
    const labels = (row.nodes || [])
      .map((n) => (n && n.label) || '').filter(Boolean).join(' \u00b7 ');
    return '<p class="dim">' + escapeHtml(row.text || 'flowchart')
      + (labels ? '<br>' + escapeHtml(labels) : '') + '</p>';
  }
  if (row.kind === 'pty') {
    // Read-only terminal snapshot (refs #686): escaped
    // plain text in <pre>, honest note, no input here —
    // typing stays with the real terminal.
    const head = row.title || (row.terminal
      ? 'pty: ' + row.terminal : 'pty');
    const lines = Array.isArray(row.lines) ? row.lines : [];
    const body = lines.length
      ? '<pre class="pty">' + escapeHtml(lines.join('\n')) + '</pre>'
      : '<p class="dim">(no output yet)</p>';
    const trunc = row.truncated_lines
      ? '<p class="dim">earlier lines truncated by the backend cap</p>'
      : '';
    return '<section class="ptybox"><p class="bold">'
      + escapeHtml(head) + '</p>' + body + trunc
      + '<p class="dim">' + escapeHtml(row.note
        || 'read-only snapshot \u2014 open the terminal to type')
      + '</p></section>';
  }
  if (row.kind === 'unsupported') {
    const label = row.text ? row.text + ' \u2014 ' : '';
    return '<p class="dim">' + escapeHtml(label + (row.note || row.node || 'unsupported')) + '</p>';
  }
  const cls = row.bold ? ' class="bold"' : (row.dim ? ' class="dim"' : '');
  return '<p' + cls + '>' + escapeHtml(row.text) + '</p>';
}

function buildPanelHtml(panel, nonce) {
  const rows = (panel && panel.rows) || [];
  const body = rows.map(panelRowHtml).join('\n');
  const badge = panel && panel.badge
    ? ' <span class="badge">' + escapeHtml(panel.badge) + '</span>' : '';
  const error = panel && panel.error
    ? '<p class="dim">' + escapeHtml(panel.error) + '</p>' : '';
  const truncated = panel && panel.truncated
    ? '<p class="dim">panel truncated by the backend row limit</p>' : '';
  return '<!DOCTYPE html><html><head><meta charset="utf-8">'
    + '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; '
    + 'img-src data:; '
    + 'style-src \'nonce-' + nonce + '\'; script-src \'nonce-' + nonce + '\'">'
    + '<style nonce="' + nonce + '">'
    + 'body{font-family:var(--vscode-font-family);color:var(--vscode-foreground);'
    + 'background:var(--vscode-editor-background);padding:12px}'
    + 'p{margin:6px 0;white-space:pre-wrap;word-break:break-word}'
    + '.bold{font-weight:600}.dim{opacity:.65}'
    + 'button{display:block;margin:6px 0;padding:4px 12px;cursor:pointer;'
    + 'color:var(--vscode-button-foreground);background:var(--vscode-button-background);'
    + 'border:1px solid var(--vscode-button-border,transparent);border-radius:2px}'
    + 'button:hover{background:var(--vscode-button-hoverBackground)}'
    + 'button.active{outline:1px solid var(--vscode-focusBorder)}'
    + 'button:disabled{opacity:.5;cursor:default}'
    + '.badge{font-weight:600}'
    + '.group{border:1px solid var(--vscode-panel-border);border-radius:4px;'
    + 'padding:6px 10px;margin:8px 0}'
    + '.group.row{display:flex;gap:8px;flex-wrap:wrap;align-items:start}'
    + '.field{display:flex;gap:6px;align-items:start;margin:6px 0}'
    + '.field input,.field textarea{flex:1;padding:4px 6px;'
    + 'color:var(--vscode-input-foreground);background:var(--vscode-input-background);'
    + 'border:1px solid var(--vscode-input-border,transparent);border-radius:2px;'
    + 'font-family:var(--vscode-font-family)}'
    + 'img{max-width:100%;height:auto;display:block;margin:6px 0}'
    + '.ptybox{border:1px solid var(--vscode-panel-border);border-radius:4px;'
    + 'padding:6px 10px;margin:8px 0}'
    + 'pre.pty{font-family:var(--vscode-editor-font-family,monospace);'
    + 'font-size:var(--vscode-editor-font-size,12px);white-space:pre;'
    + 'overflow:auto;margin:6px 0;padding:6px;'
    + 'background:var(--vscode-textCodeBlock-background,transparent);'
    + 'border-radius:2px}'
    + 'svg.canvas{width:100%;height:auto;display:block;margin:6px 0}'
    + '</style></head><body>'
    + '<h3>' + escapeHtml(panel && panel.title) + badge + '</h3>'
    + body + error + truncated
    + '<script nonce="' + nonce + '">'
    + 'const vscode=acquireVsCodeApi();'
    + 'document.querySelectorAll("button[data-id]").forEach((b)=>{'
    + 'b.addEventListener("click",()=>vscode.postMessage('
    + '{type:"panel-action",id:b.dataset.id}));});'
    + 'document.querySelectorAll("button[data-submit]").forEach((b)=>{'
    + 'b.addEventListener("click",()=>{'
    + 'const f=document.querySelector('
    + '"[data-input=\\""+b.dataset.submit+"\\"]");'
    + 'vscode.postMessage({type:"panel-input",'
    + 'id:b.dataset.submit,value:f?f.value:""});});});'
    + 'document.querySelectorAll("input[data-input]").forEach((f)=>{'
    + 'f.addEventListener("keydown",(e)=>{'
    + 'if(e.key==="Enter")vscode.postMessage({type:"panel-input",'
    + 'id:f.dataset.input,value:f.value});});});'
    + '</script></body></html>';
}

/**
 * JSON-lines client for the headless protocol.
 *
 * Options: socketPath, onSnapshot(snapshot), onNotify(event),
 * onEvent(event), onState(state, detail), onError(err), reconnect
 * (default true), reconnectMinMs / reconnectMaxMs backoff bounds,
 * debounceMs for coalescing snapshot.invalidated bursts.
 *
 * onEvent is the generic event callback, in addition to onNotify: it
 * is called for focus.changed / space.changed / handover.changed and
 * for unknown events (not for snapshot.invalidated, which schedules a
 * refresh, nor notify, which goes to onNotify). focus/space/handover
 * events update this.focusedPane / this.space / this.handover (the
 * focus() method owns the name `focus`) and the cached
 * snapshot's frontend/handover in place, so the UI can re-render from
 * the event without a round trip; onEvent is then the UI's cue to
 * refresh its rendering. A snapshot refresh remains server truth and
 * overwrites all three.
 */
class HeadlessClient {
  constructor(options) {
    const opts = options || {};
    if (!opts.socketPath) throw new Error('HeadlessClient: socketPath required');
    this.socketPath = opts.socketPath;
    this.onSnapshot = opts.onSnapshot || (() => {});
    this.onNotify = opts.onNotify || (() => {});
    this.onEvent = opts.onEvent || (() => {});
    this.onState = opts.onState || (() => {});
    this.onError = opts.onError || (() => {});
    this.reconnectEnabled = opts.reconnect !== false;
    this.reconnectMinMs = opts.reconnectMinMs || 500;
    this.reconnectMaxMs = opts.reconnectMaxMs || 10000;
    this.debounceMs = opts.debounceMs == null ? 150 : opts.debounceMs;

    this.state = 'disconnected'; // disconnected | connecting | connected
    this.hello = null;
    this.snapshot = null;
    this.focusedPane = null; // focused pane address (this connection)
    this.space = null; // current space id (this connection)
    this.handover = null; // null | { pane, owner, since }
    this.lastError = null;

    this._socket = null;
    this._buffer = '';
    this._nextId = 1;
    this._pending = new Map();
    this._disposed = false;
    this._backoffMs = this.reconnectMinMs;
    this._reconnectTimer = null;
    this._debounceTimer = null;
  }

  _setState(state, detail) {
    this.state = state;
    try { this.onState(state, detail); } catch (_) { /* listener bug */ }
  }

  connect() {
    if (this._disposed) return;
    if (this.state === 'connecting' || this.state === 'connected') return;
    this._clearReconnect();
    this._setState('connecting');
    const socket = net.createConnection(this.socketPath);
    this._socket = socket;
    socket.setEncoding('utf8');
    socket.on('connect', () => { this._onConnect(); });
    socket.on('data', (chunk) => { this._onData(chunk); });
    socket.on('error', (err) => {
      this.lastError = err;
      try { this.onError(err); } catch (_) { /* listener bug */ }
      // 'close' follows and drives reconnect.
    });
    socket.on('close', () => { this._onClose(socket); });
  }

  async _onConnect() {
    try {
      const hello = await this.request('hello', {
        version: PROTOCOL_VERSION,
        frontend: 'vscode',
        capabilities: CAPABILITIES.slice(),
      });
      this.hello = hello;
      this._backoffMs = this.reconnectMinMs;
      this._setState('connected');
      await this.refresh();
    } catch (err) {
      this.lastError = err;
      try { this.onError(err); } catch (_) { /* listener bug */ }
      if (this._socket) this._socket.destroy();
    }
  }

  _onClose(socket) {
    if (this._socket === socket) this._socket = null;
    this._buffer = '';
    this.hello = null;
    this.focusedPane = null;
    this.space = null;
    this.handover = null;
    for (const [, pending] of this._pending) {
      pending.reject(new Error('headless connection closed'));
    }
    this._pending.clear();
    this._setState('disconnected', this.lastError);
    if (!this._disposed && this.reconnectEnabled) this._scheduleReconnect();
  }

  _scheduleReconnect() {
    this._clearReconnect();
    const delay = this._backoffMs;
    this._backoffMs = Math.min(this._backoffMs * 2, this.reconnectMaxMs);
    this._reconnectTimer = setTimeout(() => {
      this._reconnectTimer = null;
      this.connect();
    }, delay);
    if (this._reconnectTimer.unref) this._reconnectTimer.unref();
  }

  _clearReconnect() {
    if (this._reconnectTimer) {
      clearTimeout(this._reconnectTimer);
      this._reconnectTimer = null;
    }
  }

  _onData(chunk) {
    this._buffer += chunk;
    let idx;
    while ((idx = this._buffer.indexOf('\n')) >= 0) {
      const line = this._buffer.slice(0, idx).trim();
      this._buffer = this._buffer.slice(idx + 1);
      if (line) this._onLine(line);
    }
  }

  /** Mirror focusedPane/space/handover into the cached snapshot. */
  _syncCachedSnapshot() {
    if (!this.snapshot) return;
    const frontend = this.snapshot.frontend || {};
    this.snapshot.frontend = Object.assign({}, frontend, {
      name: frontend.name || 'vscode',
      focus: this.focusedPane,
      space: this.space,
    });
    this.snapshot.handover = this.handover;
  }

  _onEvent(msg) {
    if (msg.event === 'focus.changed') {
      this.focusedPane = msg.pane != null ? msg.pane : null;
      if (msg.space != null) this.space = msg.space;
      this._syncCachedSnapshot();
    } else if (msg.event === 'space.changed') {
      this.space = msg.space != null ? msg.space : null;
      this._syncCachedSnapshot();
    } else if (msg.event === 'handover.changed') {
      this.handover = msg.handover != null ? msg.handover : null;
      this._syncCachedSnapshot();
    }
    // Unknown events fall through: state untouched, still reported.
    try { this.onEvent(msg); } catch (_) { /* listener bug */ }
  }

  _onLine(line) {
    let msg;
    try {
      msg = JSON.parse(line);
    } catch (err) {
      // Malformed line: report, never crash, keep the connection.
      this.lastError = err;
      try { this.onError(new Error('malformed line from headless: ' + line.slice(0, 120))); } catch (_) { /* listener bug */ }
      return;
    }
    if (msg && msg.type === 'event') {
      if (msg.event === 'snapshot.invalidated') this._scheduleRefresh();
      else if (msg.event === 'notify') {
        try { this.onNotify(msg); } catch (_) { /* listener bug */ }
      } else {
        this._onEvent(msg);
      }
      return;
    }
    if (msg && msg.id != null && this._pending.has(msg.id)) {
      const pending = this._pending.get(msg.id);
      this._pending.delete(msg.id);
      if (msg.type === 'error') {
        const err = new Error(msg.error || 'headless error');
        err.reply = msg;
        try { this.onError(err); } catch (_) { /* listener bug */ }
        pending.reject(err);
      } else {
        pending.resolve(msg);
      }
      return;
    }
    // Unsolicited non-event message: unknown fields/messages ignored.
  }

  _scheduleRefresh() {
    if (this._debounceTimer) return;
    this._debounceTimer = setTimeout(() => {
      this._debounceTimer = null;
      this.refresh().catch(() => { /* surfaced via onError/state */ });
    }, this.debounceMs);
    if (this._debounceTimer.unref) this._debounceTimer.unref();
  }

  /** Send one request; resolves with the reply, rejects on error reply. */
  request(type, extra) {
    if (!this._socket || this._socket.destroyed) {
      return Promise.reject(new Error('not connected to headless socket ' + this.socketPath));
    }
    const id = this._nextId++;
    const msg = Object.assign({ id, type }, extra || {});
    return new Promise((resolve, reject) => {
      this._pending.set(id, { resolve, reject });
      this._socket.write(JSON.stringify(msg) + '\n', (err) => {
        if (err) {
          this._pending.delete(id);
          reject(err);
        }
      });
    });
  }

  /** Ask for a fresh snapshot; also delivered via onSnapshot. */
  async refresh() {
    const snap = await this.request('snapshot');
    this.snapshot = snap;
    if (snap.frontend) {
      if ('focus' in snap.frontend) this.focusedPane = snap.frontend.focus;
      if ('space' in snap.frontend) this.space = snap.frontend.space;
    }
    if ('handover' in snap) this.handover = snap.handover;
    try { this.onSnapshot(snap); } catch (_) { /* listener bug */ }
    return snap;
  }

  /**
   * One command verb. State-changing verbs (focus / space / handover /
   * open-terminal) refresh the snapshot afterwards (errors ignored)
   * so UI state is server truth, not the optimistic local guess.
   */
  async _command(type, extra, refreshAfter) {
    const reply = await this.request(type, extra);
    if (refreshAfter) {
      try { await this.refresh(); } catch (_) { /* reply still stands */ }
    }
    return reply;
  }

  /** Focus a pane on this connection. */
  async focus(pane) {
    const address = paneAddress(pane);
    const reply = await this.request('focus', { pane: address });
    this.focusedPane = address;
    this._syncCachedSnapshot();
    try { await this.refresh(); } catch (_) { /* reply still stands */ }
    return reply;
  }

  /** Switch this connection's current space. */
  async switchSpace(space) {
    const id = space && typeof space === 'object' ? space.id : space;
    const reply = await this.request('space', { action: 'switch', space: id });
    this.space = id;
    this._syncCachedSnapshot();
    try { await this.refresh(); } catch (_) { /* reply still stands */ }
    return reply;
  }

  /**
   * Ask an agent a question. Omit pane (null/undefined) to let the
   * server resolve the master agent. No snapshot refresh: the server
   * invalidates when something changes.
   */
  ask(text, pane) {
    const extra = { text };
    if (pane != null) extra.pane = paneAddress(pane);
    return this._command('ask', extra, false);
  }

  /**
   * Send a payload to a pane: { pane, kind: 'text'|'file'|'selection',
   * text?, path?, range? }. No snapshot refresh (see ask).
   */
  send(payload) {
    return this._command('send', Object.assign({}, payload), false);
  }

  /** Request handover (write access) for a pane. */
  async handoverRequest(pane) {
    const reply = await this.request('handover', {
      action: 'request', pane: paneAddress(pane),
    });
    if (reply && 'handover' in reply) {
      this.handover = reply.handover;
      this._syncCachedSnapshot();
    }
    try { await this.refresh(); } catch (_) { /* reply still stands */ }
    return reply;
  }

  /** Release handover, whoever holds it on this connection. */
  async handoverRelease() {
    const reply = await this.request('handover', { action: 'release' });
    this.handover = null;
    this._syncCachedSnapshot();
    try { await this.refresh(); } catch (_) { /* reply still stands */ }
    return reply;
  }

  /**
   * Open a terminal. cwd/space optional: omitted fields let the
   * server fall back to the focused pane/space. The reply may carry
   * the new pane address and/or a note.
   */
  openTerminal(cwd, space) {
    const extra = {};
    if (cwd) extra.cwd = cwd;
    if (space) extra.space = space && typeof space === 'object' ? space.id : space;
    return this._command('open-terminal', extra, true);
  }

  /**
   * Open a universal mod by name (refs #673 slice A). The server
   * spawns a real rtui --mod pane; refresh afterwards so the new
   * pane shows from server truth.
   */
  openMod(name) {
    return this._command(
      'mod', { action: 'open', ...modRef(name) }, true);
  }

  /**
   * Declarative panel tree for a mod (refs #673 B1): the
   * backend runs the mod once and returns rows/buttons/inputs/images/groups.
   * No refresh: the reply carries the tree.
   */
  modPanel(name) {
    return this._command(
      'mod', { action: 'panel', ...modRef(name) }, false);
  }

  /** Click one panel button; reply carries the new tree. */
  modPanelAction(name, id) {
    return this._command(
      'mod',
      { action: 'panel-action', ...modRef(name), button: id },
      false);
  }

  /** Submit one panel input value (refs #673 B2). */
  modPanelInput(name, id, value) {
    return this._command(
      'mod',
      {
        action: 'panel-input', ...modRef(name),
        input: id, value: String(value ?? ''),
      },
      false);
  }

  dispose() {
    this._disposed = true;
    this._clearReconnect();
    if (this._debounceTimer) {
      clearTimeout(this._debounceTimer);
      this._debounceTimer = null;
    }
    if (this._socket) {
      this._socket.destroy();
      this._socket = null;
    }
    this._setState('disconnected');
  }
}

// ---------------------------------------------------------------------------
// VS Code side (only runs inside the extension host)
// ---------------------------------------------------------------------------

let activeClient = null;
let treeProvider = null;
let modsProvider = null;
let statusBarItem = null;

function config() {
  const cfg = vscode.workspace.getConfiguration('herdrRtui');
  return {
    socketPath: String(cfg.get('socketPath') || '').trim(),
    session: String(cfg.get('session') || 'default').trim() || 'default',
    binaryPath: String(cfg.get('binaryPath') || 'herdr-rtui').trim() || 'herdr-rtui',
    autoConnect: cfg.get('autoConnect') !== false,
  };
}

function socketPathFor(cfg) {
  return cfg.socketPath || defaultSocketPath(cfg.session);
}

function shellQuote(s) {
  return "'" + String(s).replace(/'/g, "'\\''") + "'";
}

/**
 * Command handlers get different argument shapes: a pane object from
 * the tree item command, a tree node ({ pane } / { space }) from
 * view/item/context menus, a Uri from Explorer, or nothing from the
 * palette. These normalizers accept all of them.
 */
function paneFromArg(arg) {
  if (!arg) return null;
  if (arg.pane && arg.pane.address) return arg.pane;
  if (arg.address) return arg;
  return null;
}

function spaceFromArg(arg) {
  if (!arg) return null;
  if (arg.space && arg.space.id) return arg.space;
  if (arg.id && !arg.address) return arg;
  return null;
}

function paneBits(pane) {
  if (!pane) return '?';
  return [pane.label, pane.address, pane.status, pane.cwd]
    .filter(Boolean).join(' · ');
}

function paneName(pane) {
  if (!pane) return 'master agent';
  return pane.label && pane.label !== pane.address
    ? pane.label + ' (' + pane.address + ')'
    : String(pane.address || pane.label || '?');
}

/** "label (address)" from a reply's label/pane fields, else fallback. */
function replyTarget(reply, fallbackPane) {
  if (reply && (reply.label || reply.pane)) {
    return reply.label && reply.pane && reply.label !== reply.pane
      ? reply.label + ' (' + reply.pane + ')'
      : String(reply.label || reply.pane);
  }
  return paneName(fallbackPane);
}

function currentSnapshot() {
  return (activeClient && activeClient.snapshot)
    || (treeProvider && treeProvider.snapshot) || null;
}

/**
 * Connected client or null. When not connected: say so verbatim,
 * kick off a connect attempt, and let the caller bail — the user
 * retries once the tree shows panes.
 */
function requireClient() {
  if (activeClient && activeClient.state === 'connected') return activeClient;
  const socketPath = (treeProvider && treeProvider.socketPath)
    || socketPathFor(config());
  vscode.window.showErrorMessage(
    'herdr-rtui: not connected to headless socket ' + socketPath
    + ' — starting connect; is `herdr-rtui --headless` running? Try again in a moment.');
  startClient();
  return null;
}

/**
 * Quick-pick a pane, agents first. Returns the pane, null for the
 * master-agent entry (only when allowMaster), or undefined when the
 * user cancelled. focusedFirst puts the focused pane on top (send
 * usually targets where you already are).
 */
async function pickPane(options) {
  const opts = options || {};
  const snap = currentSnapshot();
  const panes = (snap && snap.panes) || [];
  if (panes.length === 0) {
    throw new Error('no panes in snapshot yet — connect / refresh first');
  }
  let ordered = sortPanesForPick(panes);
  const focus = snap.frontend && snap.frontend.focus;
  if (opts.focusedFirst && focus) {
    const at = ordered.findIndex((p) => p.address === focus);
    if (at > 0) ordered = [ordered[at]].concat(ordered.slice(0, at), ordered.slice(at + 1));
  }
  const items = ordered.map((pane) => {
    const parts = [];
    if (pane.address === focus) parts.push('focused');
    if (pane.status) parts.push(pane.status);
    if (pane.agent && pane.agent.kind) parts.push(pane.agent.kind);
    if (snap.handover && snap.handover.pane === pane.address) {
      parts.push('handover: ' + (snap.handover.owner || '?'));
    }
    return {
      label: (pane.label || pane.address) + '  ' + pane.address,
      description: parts.join(' · '),
      detail: [pane.cwd, pane.space].filter(Boolean).join(' · ') || undefined,
      pane,
    };
  });
  if (opts.allowMaster) {
    items.unshift({
      label: 'Master agent (server resolves)',
      description: 'no pane — the server picks the master',
      pane: null,
    });
  }
  const picked = await vscode.window.showQuickPick(items, {
    placeHolder: opts.placeHolder || 'Pick a pane',
    matchOnDescription: true,
    matchOnDetail: true,
  });
  if (!picked) return undefined;
  return picked.pane;
}

/** Quick-pick a space; returns the space or undefined on cancel. */
async function pickSpace() {
  const snap = currentSnapshot();
  const spaces = (snap && snap.spaces) || [];
  if (spaces.length === 0) {
    throw new Error('no spaces in snapshot yet — connect / refresh first');
  }
  const current = snap.frontend && snap.frontend.space;
  const items = spaces.map((space) => {
    const parts = [];
    if (space.id === current) parts.push('current');
    if (space.machine) parts.push(space.machine);
    if (space.panes != null) {
      parts.push(space.panes + (space.panes === 1 ? ' pane' : ' panes'));
    }
    return {
      label: space.label || space.id,
      description: parts.join(' · '),
      detail: space.dir || space.id,
      space,
    };
  });
  const picked = await vscode.window.showQuickPick(items, {
    placeHolder: 'Switch to space',
    matchOnDescription: true,
    matchOnDetail: true,
  });
  return picked ? picked.space : undefined;
}

class SpacesTreeProvider {
  constructor() {
    this._onDidChange = new vscode.EventEmitter();
    this.onDidChangeTreeData = this._onDidChange.event;
    this.snapshot = null;
    this.state = 'disconnected';
    this.socketPath = '';
    this.lastError = null;
  }

  refresh() { this._onDidChange.fire(); }

  getTreeItem(node) { return node.item; }

  getChildren(node) {
    if (node) return node.children || [];
    return this._roots();
  }

  _message(label, description, icon, command) {
    const item = new vscode.TreeItem(label, vscode.TreeItemCollapsibleState.None);
    item.description = description;
    item.iconPath = new vscode.ThemeIcon(icon);
    if (command) item.command = command;
    return { item, children: [] };
  }

  _roots() {
    if (this.state !== 'connected' || !this.snapshot) {
      const why = this.state === 'connecting' ? 'connecting…' : 'not connected';
      return [
        this._message('herdr-rtui headless: ' + why, this.socketPath, 'plug',
          { command: 'herdr-rtui.connect', title: 'Connect' }),
        this._message('Start it with: herdr-rtui --headless',
          'then click Connect', 'terminal',
          { command: 'herdr-rtui.openTui', title: 'Open TUI in Terminal' }),
      ];
    }
    const snap = this.snapshot;
    if (!snap.live) {
      const diag = (snap.diagnostic && snap.diagnostic[0]) || 'hc not connected';
      return [
        this._message('herdr-core not connected', String(diag), 'warning',
          { command: 'herdr-rtui.refresh', title: 'Refresh' }),
        this._message('Start hc, or open the TUI', 'snapshot is live:false', 'terminal',
          { command: 'herdr-rtui.openTui', title: 'Open TUI in Terminal' }),
      ];
    }
    const roots = buildTree(snap);
    if (roots.length === 0) {
      return [this._message('No panes', 'hc is live, nothing running yet', 'circle-outline',
        { command: 'herdr-rtui.refresh', title: 'Refresh' })];
    }
    return roots.map((root) => this._spaceNode(root));
  }

  _spaceNode(root) {
    const space = root.space;
    const snap = this.snapshot || {};
    const blocked = root.panes.filter((p) => p.status === 'blocked').length;
    const parts = [];
    if (snap.frontend && snap.frontend.space === space.id) parts.push('current');
    if (space.machine) parts.push(space.machine);
    parts.push(root.panes.length + (root.panes.length === 1 ? ' pane' : ' panes'));
    if (blocked) parts.push(blocked + ' blocked');
    const item = new vscode.TreeItem(
      space.label || space.id, vscode.TreeItemCollapsibleState.Expanded);
    item.description = parts.join(' · ');
    item.iconPath = new vscode.ThemeIcon(blocked ? 'warning' : 'folder');
    item.tooltip = [space.id, space.dir].filter(Boolean).join('\n');
    item.contextValue = 'herdrSpace';
    return { item, space, children: root.panes.map((p) => this._paneNode(p)) };
  }

  _paneNode(pane) {
    const snap = this.snapshot || {};
    const item = new vscode.TreeItem(
      (pane.label || pane.address) + '  ' + pane.address,
      vscode.TreeItemCollapsibleState.None);
    const parts = [];
    if (snap.frontend && snap.frontend.focus === pane.address) parts.push('focused');
    if (pane.status) parts.push(pane.status);
    if (pane.agent && pane.agent.kind) parts.push(pane.agent.kind);
    if (pane.agent && pane.agent.reach) parts.push('reach: ' + pane.agent.reach);
    if (snap.handover && snap.handover.pane === pane.address) {
      parts.push('handover: ' + (snap.handover.owner || '?'));
    }
    item.description = parts.join(' · ');
    item.iconPath = new vscode.ThemeIcon(statusIconName(pane.status));
    item.tooltip = [pane.cwd, pane.machine, pane.space].filter(Boolean).join('\n');
    item.contextValue = 'herdrPane';
    item.command = {
      command: 'herdr-rtui.focusPane',
      title: 'Focus Pane',
      arguments: [pane],
    };
    return { item, pane, children: [] };
  }
}

/** Mods view (refs #673): renders snapshot mods[] only. */
class ModsTreeProvider {
  constructor() {
    this._onDidChange = new vscode.EventEmitter();
    this.onDidChangeTreeData = this._onDidChange.event;
  }

  refresh() { this._onDidChange.fire(); }

  getTreeItem(node) { return node.item; }

  getChildren() {
    const snap = treeProvider && treeProvider.snapshot;
    if (!treeProvider || treeProvider.state !== 'connected' || !snap) {
      const item = new vscode.TreeItem(
        'herdr-rtui headless: not connected',
        vscode.TreeItemCollapsibleState.None);
      item.iconPath = new vscode.ThemeIcon('plug');
      item.command = { command: 'herdr-rtui.connect', title: 'Connect' };
      return [{ item, children: [] }];
    }
    const mods = buildModRows(snap);
    if (mods.length === 0) {
      const item = new vscode.TreeItem(
        'No mods', vscode.TreeItemCollapsibleState.None);
      item.description = 'backend catalog is empty';
      item.iconPath = new vscode.ThemeIcon('circle-outline');
      return [{ item, children: [] }];
    }
    return mods.map((mod) => {
      const glyph = mod.icon ? mod.icon + ' ' : '';
      const item = new vscode.TreeItem(
        glyph + (mod.label || mod.name),
        vscode.TreeItemCollapsibleState.None);
      item.description = modDescription(mod);
      item.iconPath = new vscode.ThemeIcon(
        mod.badge ? 'warning' : 'extensions');
      item.tooltip = [mod.name, mod.source,
        mod.trust ? 'trust: ' + mod.trust : null,
        mod.dir,
        (mod.commands || []).join(', ') || 'no commands',
        mod.error].filter(Boolean).join('\n');
      item.contextValue = 'herdrMod';
      if ((mod.commands || []).includes('panel')) {
        item.command = {
          command: 'herdr-rtui.openPanel',
          title: 'Open Mod Panel',
          arguments: [mod],
        };
      } else if ((mod.commands || []).includes('open')) {
        item.command = {
          command: 'herdr-rtui.openMod',
          title: 'Open Mod',
          arguments: [mod],
        };
      }
      return { item, mod, children: [] };
    });
  }
}

function updateStatusBar() {
  if (!statusBarItem || !treeProvider) return;
  const snap = treeProvider.snapshot;
  if (treeProvider.state === 'connected' && snap && snap.live) {
    const blocked = blockedCount(snap);
    const panes = (snap.panes || []).length;
    let text = '$(terminal) herdr-rtui: ' + panes + ' pane' + (panes === 1 ? '' : 's');
    if (snap.frontend && snap.frontend.focus) {
      text += ' · focus ' + snap.frontend.focus;
    }
    if (snap.handover && snap.handover.owner) {
      text += ' · handover ' + snap.handover.owner;
    }
    if (blocked) text += '  $(warning) ' + blocked + ' blocked';
    statusBarItem.text = text;
  } else if (treeProvider.state === 'connected') {
    statusBarItem.text = '$(warning) herdr-rtui: hc not connected';
  } else if (treeProvider.state === 'connecting') {
    statusBarItem.text = '$(sync~spin) herdr-rtui: connecting';
  } else {
    statusBarItem.text = '$(circle-outline) herdr-rtui: not connected';
  }
  statusBarItem.tooltip = 'herdr-rtui headless socket: ' + treeProvider.socketPath
    + '\nClick to refresh';
  statusBarItem.show();
}

function startClient() {
  const cfg = config();
  const socketPath = socketPathFor(cfg);
  if (activeClient) activeClient.dispose();
  treeProvider.socketPath = socketPath;
  treeProvider.snapshot = null;
  activeClient = new HeadlessClient({
    socketPath,
    onSnapshot: (snap) => {
      treeProvider.snapshot = snap;
      treeProvider.refresh();
      if (modsProvider) modsProvider.refresh();
      updateStatusBar();
    },
    onNotify: (event) => {
      const label = event.label || event.pane || 'pane';
      vscode.window.showWarningMessage(
        'herdr-rtui: pane blocked: ' + label + ' (' + (event.pane || '?') + ')');
    },
    onEvent: (event) => {
      if (event && event.event === 'panel.changed' && event.panel) {
        const entry = panelViews.get(
          event.dir ? event.mod + '\0' + event.dir : event.mod);
        if (entry) {
          if (event.closed) entry.panel.dispose();
          else renderPanel(entry, event.panel);
        }
      }
      // focus/space/handover events already updated the client's
      // cached snapshot in place; just re-render from it.
      if (activeClient && activeClient.snapshot) {
        treeProvider.snapshot = activeClient.snapshot;
      }
      treeProvider.refresh();
      if (modsProvider) modsProvider.refresh();
      updateStatusBar();
    },
    onState: (state, detail) => {
      treeProvider.state = state;
      treeProvider.lastError = detail || null;
      treeProvider.refresh();
      if (modsProvider) modsProvider.refresh();
      updateStatusBar();
    },
    onError: () => { /* state + tree carry the honest status */ },
  });
  activeClient.connect();
  return activeClient;
}

/** Register a command whose failures surface verbatim to the user. */
function command(id, handler) {
  return vscode.commands.registerCommand(id, async (...args) => {
    try {
      await handler(...args);
    } catch (err) {
      vscode.window.showErrorMessage(
        'herdr-rtui: ' + (err && err.message ? err.message : String(err)));
    }
  });
}

const panelViews = new Map();

function panelNonce() {
  let out = '';
  const chars = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';
  for (let i = 0; i < 32; i++) {
    out += chars[Math.floor(Math.random() * chars.length)];
  }
  return out;
}

/**
 * Render one panel tree into its webview, skipping an
 * identical tree (refs #686 slice 0: ticker/data push
 * can arrive several times a second; re-setting html
 * would drop input focus/value for no visual change).
 * Returns true when it actually re-rendered.
 */
function renderPanel(entry, panel) {
  const key = JSON.stringify(panel);
  if (entry.lastPanelJson === key) return false;
  entry.lastPanelJson = key;
  entry.panel.webview.html = buildPanelHtml(panel, panelNonce());
  return true;
}

/**
 * Open/reveal the webview for one mod panel and render
 * the backend tree. Button clicks go back over the
 * protocol; panel.changed events re-render. One webview
 * per mod, matching the one backend instance.
 */
async function showPanel(client, mod) {
  const reply = await client.modPanel(mod);
  const viewKey = mod.dir ? mod.name + '\0' + mod.dir : mod.name;
  let entry = panelViews.get(viewKey);
  if (!entry) {
    const webviewPanel = vscode.window.createWebviewPanel(
      'herdr-rtui.panel',
      'herdr-rtui: ' + (mod.label || mod.name),
      vscode.ViewColumn.Beside,
      { enableScripts: true, retainContextWhenHidden: true });
    entry = { panel: webviewPanel, mod };
    panelViews.set(viewKey, entry);
    webviewPanel.onDidDispose(() => panelViews.delete(viewKey));
    webviewPanel.webview.onDidReceiveMessage(async (msg) => {
      if (!msg || !msg.id
        || (msg.type !== 'panel-action' && msg.type !== 'panel-input')) return;
      try {
        const c = requireClient();
        if (!c) return;
        const r = msg.type === 'panel-input'
          ? await c.modPanelInput(mod, msg.id, msg.value)
          : await c.modPanelAction(mod, msg.id);
        if (r.closed) {
          webviewPanel.dispose();
          return;
        }
        renderPanel(entry, r.panel);
        if (r.ignored_effects && r.ignored_effects.length) {
          vscode.window.showInformationMessage(
            'herdr-rtui: panel effect not executed headless: '
            + r.ignored_effects.join(', '));
        }
      } catch (err) {
        vscode.window.showErrorMessage(
          'herdr-rtui: ' + (err && err.message ? err.message : String(err)));
      }
    });
  }
  renderPanel(entry, reply.panel);
  entry.panel.reveal();
}

function activate(context) {
  if (!vscode) return;
  treeProvider = new SpacesTreeProvider();
  treeProvider.socketPath = socketPathFor(config());
  context.subscriptions.push(
    vscode.window.registerTreeDataProvider('herdr-rtui.spaces', treeProvider));
  modsProvider = new ModsTreeProvider();
  context.subscriptions.push(
    vscode.window.registerTreeDataProvider('herdr-rtui.mods', modsProvider));

  statusBarItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 90);
  statusBarItem.command = 'herdr-rtui.refresh';
  context.subscriptions.push(statusBarItem);
  updateStatusBar();

  context.subscriptions.push(
    vscode.commands.registerCommand('herdr-rtui.refresh', async () => {
      if (!activeClient || activeClient.state !== 'connected') {
        startClient();
        return;
      }
      try { await activeClient.refresh(); } catch (_) { startClient(); }
    }),
    vscode.commands.registerCommand('herdr-rtui.connect', () => { startClient(); }),
    vscode.commands.registerCommand('herdr-rtui.openTui', () => {
      const cfg = config();
      const terminal = vscode.window.createTerminal({ name: 'herdr-rtui' });
      terminal.show();
      terminal.sendText(shellQuote(cfg.binaryPath) + ' --session ' + shellQuote(cfg.session));
    }),

    command('herdr-rtui.showPane', async (arg) => {
      let pane = paneFromArg(arg);
      if (!pane) {
        if (!requireClient()) return;
        pane = await pickPane({ placeHolder: 'Show pane' });
        if (!pane) return;
      }
      vscode.window.showInformationMessage('herdr-rtui pane: ' + paneBits(pane));
    }),

    command('herdr-rtui.focusPane', async (arg) => {
      const client = requireClient();
      if (!client) return;
      let pane = paneFromArg(arg);
      if (!pane) pane = await pickPane({ placeHolder: 'Focus pane' });
      if (!pane) return;
      await client.focus(pane.address);
      vscode.window.showInformationMessage(
        'herdr-rtui: focused ' + paneBits(pane));
    }),

    command('herdr-rtui.ask', async (arg) => {
      const client = requireClient();
      if (!client) return;
      let pane = paneFromArg(arg);
      if (!pane) {
        pane = await pickPane({
          allowMaster: true,
          placeHolder: 'Ask which agent?',
        });
        if (pane === undefined) return; // cancelled (null = master)
      }
      const text = await vscode.window.showInputBox({
        prompt: 'Ask ' + paneName(pane),
        placeHolder: 'Question for the agent',
      });
      if (!text || !text.trim()) return;
      const reply = await client.ask(text, pane ? pane.address : null);
      vscode.window.showInformationMessage(
        'herdr-rtui: ask sent → ' + replyTarget(reply, pane));
    }),

    command('herdr-rtui.sendText', async (arg) => {
      const client = requireClient();
      if (!client) return;
      let pane = paneFromArg(arg);
      if (!pane) {
        pane = await pickPane({ focusedFirst: true, placeHolder: 'Send text to pane' });
        if (!pane) return;
      }
      const text = await vscode.window.showInputBox({
        prompt: 'Send text to ' + paneName(pane),
        placeHolder: 'Text to send',
      });
      if (!text) return;
      await client.send({ pane: pane.address, kind: 'text', text });
      vscode.window.showInformationMessage(
        'herdr-rtui: sent text → ' + paneName(pane));
    }),

    command('herdr-rtui.sendSelection', async () => {
      const client = requireClient();
      if (!client) return;
      const editor = vscode.window.activeTextEditor;
      if (!editor) throw new Error('no active editor — open a file and select text first');
      const selection = editor.selection;
      if (!selection || selection.isEmpty) {
        throw new Error('selection is empty — select some text first');
      }
      const payload = buildSelectionPayload(
        editor.document.uri.fsPath,
        editor.document.getText(selection),
        { start: selection.start.line + 1, end: selection.end.line + 1 });
      const pane = await pickPane({
        focusedFirst: true, placeHolder: 'Send selection to pane',
      });
      if (!pane) return;
      await client.send(Object.assign({ pane: pane.address }, payload));
      vscode.window.showInformationMessage(
        'herdr-rtui: sent selection ' + payload.path
        + ':' + payload.range.start + '-' + payload.range.end
        + ' → ' + paneName(pane));
    }),

    command('herdr-rtui.sendFile', async (arg) => {
      const client = requireClient();
      if (!client) return;
      // Explorer passes a Uri; editor/palette fall back to the
      // active editor. Only the path is sent, never file contents.
      let filePath = arg && arg.fsPath ? arg.fsPath : null;
      if (!filePath) {
        const editor = vscode.window.activeTextEditor;
        if (editor) filePath = editor.document.uri.fsPath;
      }
      if (!filePath) {
        throw new Error('no file — right-click a file in Explorer or open one first');
      }
      const pane = await pickPane({
        focusedFirst: true, placeHolder: 'Send file path to pane',
      });
      if (!pane) return;
      await client.send({ pane: pane.address, kind: 'file', path: filePath });
      vscode.window.showInformationMessage(
        'herdr-rtui: sent file ' + filePath + ' → ' + paneName(pane));
    }),

    command('herdr-rtui.switchSpace', async (arg) => {
      const client = requireClient();
      if (!client) return;
      let space = spaceFromArg(arg);
      if (!space) space = await pickSpace();
      if (!space) return;
      await client.switchSpace(space.id);
      vscode.window.showInformationMessage(
        'herdr-rtui: switched space → ' + (space.label || space.id));
    }),

    command('herdr-rtui.handoverRequest', async (arg) => {
      const client = requireClient();
      if (!client) return;
      let pane = paneFromArg(arg);
      if (!pane) pane = await pickPane({ placeHolder: 'Request handover for pane' });
      if (!pane) return;
      const reply = await client.handoverRequest(pane.address);
      const owner = reply && reply.handover && reply.handover.owner;
      vscode.window.showInformationMessage(
        'herdr-rtui: handover requested → ' + paneName(pane)
        + (owner ? ' (owner: ' + owner + ')' : ''));
    }),

    command('herdr-rtui.handoverRelease', async () => {
      const client = requireClient();
      if (!client) return;
      await client.handoverRelease();
      vscode.window.showInformationMessage('herdr-rtui: handover released');
    }),

    command('herdr-rtui.openTerminal', async (arg) => {
      const client = requireClient();
      if (!client) return;
      const space = spaceFromArg(arg);
      const folders = vscode.workspace.workspaceFolders;
      const cwd = folders && folders.length ? folders[0].uri.fsPath : undefined;
      const reply = await client.openTerminal(cwd, space ? space.id : undefined);
      let message = 'herdr-rtui: terminal opened';
      if (reply && reply.pane) message += ' → ' + reply.pane;
      if (reply && reply.note) message += ' — ' + reply.note;
      vscode.window.showInformationMessage(message);
    }),

    command('herdr-rtui.openMod', async (arg) => {
      const client = requireClient();
      if (!client) return;
      let mod = arg && arg.mod ? arg.mod
        : (arg && arg.name ? arg : null);
      if (!mod) {
        const mods = buildModRows(currentSnapshot())
          .filter((m) => (m.commands || []).includes('open'));
        if (mods.length === 0) {
          throw new Error('no openable mods in snapshot yet — connect / refresh first');
        }
        const picked = await vscode.window.showQuickPick(
          mods.map((m) => ({
            label: (m.icon ? m.icon + ' ' : '') + (m.label || m.name),
            description: modDescription(m),
            mod: m,
          })),
          { placeHolder: 'Open mod', matchOnDescription: true });
        if (!picked) return;
        mod = picked.mod;
      }
      const reply = await client.openMod(mod);
      let message = 'herdr-rtui: mod opened → ' + (mod.label || mod.name);
      if (reply && reply.note) message += ' — ' + reply.note;
      vscode.window.showInformationMessage(message);
    }),

    command('herdr-rtui.openPanel', async (arg) => {
      const client = requireClient();
      if (!client) return;
      let mod = arg && arg.mod ? arg.mod
        : (arg && arg.name ? arg : null);
      if (!mod) {
        const mods = buildModRows(currentSnapshot())
          .filter((m) => (m.commands || []).includes('panel'));
        if (mods.length === 0) {
          throw new Error('no panel mods in snapshot yet — connect / refresh first');
        }
        const picked = await vscode.window.showQuickPick(
          mods.map((m) => ({
            label: (m.icon ? m.icon + ' ' : '') + (m.label || m.name),
            description: modDescription(m),
            mod: m,
          })),
          { placeHolder: 'Open mod panel', matchOnDescription: true });
        if (!picked) return;
        mod = picked.mod;
      }
      await showPanel(client, mod);
    }),

    vscode.workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration('herdrRtui')) startClient();
    }),
  );

  if (config().autoConnect) startClient();
}

function deactivate() {
  if (activeClient) {
    activeClient.dispose();
    activeClient = null;
  }
}

module.exports = {
  HeadlessClient,
  defaultSocketPath,
  statusIconName,
  buildTree,
  buildModRows,
  modDescription,
  modRef,
  escapeHtml,
  buildPanelHtml,
  renderPanel,
  blockedCount,
  sortPanesForPick,
  buildSelectionPayload,
  activate,
  deactivate,
};
