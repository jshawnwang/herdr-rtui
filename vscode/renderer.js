// Shared declarative panel renderer (refs #692 slice 5).
// One renderer for every WebView surface: VS Code webview,
// standalone browser client (vscode/web/), future Android
// WebView. Renders the 9 vocabulary wire rows (group, text,
// button, input, image, canvas, flowchart, pty,
// unsupported); all mod
// text escaped, image src data-URI only, CSP nonce inline
// only. Dispatch posts {type:'panel-action',id} /
// {type:'panel-input',id,value}; the host forwards over
// the headless protocol. No mod JS runs in this renderer.
// UMD: Node require + browser window.HerdrPanelRenderer.
(function (root, factory) {
  const api = factory();
  if (typeof module !== 'undefined' && module.exports) {
    module.exports = api;
  } else {
    root.HerdrPanelRenderer = api;
  }
})(typeof self !== 'undefined' ? self : this, function () {
'use strict';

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
 * images, nested groups. All mod text escaped, no mod JS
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

/**
 * Flowchart row -> inline SVG (refs #690): deterministic
 * layered layout (column = longest path depth, row = order
 * within the layer), escaped labels, no mod JS. Over the
 * node/edge caps, or with no usable nodes, honest text
 * fallback instead of a partial painting. Pure; exported.
 */
function panelFlowchartHtml(row) {
  const nodesIn = Array.isArray(row.nodes) ? row.nodes : [];
  const edgesIn = Array.isArray(row.edges) ? row.edges : [];
  const fallback = () => {
    const labels = nodesIn
      .map((n) => (n && n.label) || '').filter(Boolean)
      .join(' \u00b7 ');
    return '<p class="dim">' + escapeHtml(row.text || 'flowchart')
      + (labels ? '<br>' + escapeHtml(labels) : '') + '</p>';
  };
  if (!nodesIn.length || nodesIn.length > 64
      || edgesIn.length > 128) return fallback();
  const nodes = [];
  const byId = new Map();
  for (const n of nodesIn) {
    if (!n || typeof n !== 'object') continue;
    const id = String(n.id == null ? nodes.length : n.id);
    if (byId.has(id)) continue;
    const node = { id, label: String(n.label || id).slice(0, 80),
      depth: 0, row: 0,
      // Doing vs looking (refs #778): current gets a
      // marker + heavier stroke, selected a dashed ring
      // via stroke-dasharray below.
      current: !!n.current, selected: !!n.selected };
    byId.set(id, node); nodes.push(node);
  }
  if (!nodes.length) return fallback();
  const edges = [];
  for (const e of edgesIn) {
    if (!e || typeof e !== 'object') continue;
    const from = byId.get(String(e.from));
    const to = byId.get(String(e.to));
    if (!from || !to || from === to) continue;
    edges.push({ from, to,
      label: String(e.label || '').slice(0, 40) });
  }
  // Loop/back edges (refs #848, same rule as the cells
  // and SVG painters): DFS from indegree-zero roots
  // first; an edge into a node still on the DFS stack
  // never counts for layer depth, so a retry loop cannot
  // strand the first node past empty columns. It draws
  // as a labelled return lane under the boxes instead.
  const back = new Set();
  {
    const adj = new Map(nodes.map((n) => [n, []]));
    const indegree = new Map(nodes.map((n) => [n, 0]));
    edges.forEach((e, i) => {
      adj.get(e.from).push(i);
      indegree.set(e.to, indegree.get(e.to) + 1);
    });
    const state = new Map(); // 1 = on stack, 2 = done
    const roots = [
      ...nodes.filter((n) => indegree.get(n) === 0),
      ...nodes.filter((n) => indegree.get(n) > 0),
    ];
    for (const root of roots) {
      if (state.has(root)) continue;
      state.set(root, 1);
      const stack = [[root, 0]];
      while (stack.length) {
        const top = stack[stack.length - 1];
        const out = adj.get(top[0]);
        if (top[1] >= out.length) {
          state.set(top[0], 2);
          stack.pop();
          continue;
        }
        const ei = out[top[1]++];
        const to = edges[ei].to;
        if (state.get(to) === 1) back.add(ei);
        else if (!state.has(to)) {
          state.set(to, 1);
          stack.push([to, 0]);
        }
      }
    }
  }
  // Longest-path layering over forward edges only.
  for (let i = 0; i < nodes.length; i++) {
    let changed = false;
    edges.forEach((e, ei) => {
      if (back.has(ei)) return;
      if (e.to.depth < e.from.depth + 1
          && e.from.depth + 1 < nodes.length) {
        e.to.depth = e.from.depth + 1; changed = true;
      }
    });
    if (!changed) break;
  }
  edges.forEach((e, ei) => {
    if (e.to.depth <= e.from.depth) back.add(ei);
  });
  const backList = [...back].sort((a, b) => a - b);
  const laneOf = new Map(backList.map((ei, lane) => [ei, lane]));
  const layers = new Map();
  for (const n of nodes) {
    if (!layers.has(n.depth)) layers.set(n.depth, []);
    n.row = layers.get(n.depth).length;
    layers.get(n.depth).push(n);
  }
  const boxW = 150, boxH = 36, gapX = 56, gapY = 18, pad = 10;
  const cols = Math.max(...nodes.map((n) => n.depth)) + 1;
  const rows = Math.max(...[...layers.values()]
    .map((l) => l.length));
  const W = pad * 2 + cols * boxW + (cols - 1) * gapX;
  // Return lanes under the boxes, only when a back edge
  // exists (refs #848); acyclic size unchanged.
  const laneH = backList.length ? 16 * backList.length + 8 : 0;
  const H = pad * 2 + rows * boxH + (rows - 1) * gapY + laneH;
  const x = (n) => pad + n.depth * (boxW + gapX);
  const y = (n) => pad + n.row * (boxH + gapY);
  let body = '';
  edges.forEach((e, ei) => {
    if (back.has(ei)) {
      const laneY = H - pad - 8 - 16 * laneOf.get(ei);
      const sx = x(e.from) + boxW / 2, sy = y(e.from) + boxH;
      const tx = x(e.to) + boxW / 2, ty = y(e.to) + boxH;
      body += '<path d="M' + sx + ' ' + sy + ' L' + sx + ' '
        + laneY + ' L' + tx + ' ' + laneY + ' L' + tx + ' '
        + (ty + 7) + '" fill="none" stroke="currentColor" '
        + 'stroke-width="1.2"/>';
      body += '<polygon points="' + tx + ',' + ty + ' '
        + (tx - 4) + ',' + (ty + 7) + ' ' + (tx + 4) + ','
        + (ty + 7) + '" fill="currentColor"/>';
      const label = e.label ? e.label + ' \u21a9' : '\u21a9';
      body += '<text x="' + ((sx + tx) / 2) + '" y="'
        + (laneY - 3) + '" text-anchor="middle" '
        + 'font-size="11" fill="currentColor">'
        + escapeHtml(label) + '</text>';
      return;
    }
    const x1 = x(e.from) + boxW, y1 = y(e.from) + boxH / 2;
    const x2 = x(e.to), y2 = y(e.to) + boxH / 2;
    body += '<line x1="' + x1 + '" y1="' + y1 + '" x2="' + x2
      + '" y2="' + y2 + '" stroke="currentColor" '
      + 'stroke-width="1.2"/>';
    body += '<polygon points="' + x2 + ',' + y2 + ' '
      + (x2 - 7) + ',' + (y2 - 4) + ' ' + (x2 - 7) + ','
      + (y2 + 4) + '" fill="currentColor"/>';
    if (e.label) {
      body += '<text x="' + ((x1 + x2) / 2) + '" y="'
        + ((y1 + y2) / 2 - 4) + '" text-anchor="middle" '
        + 'font-size="11" fill="currentColor">'
        + escapeHtml(e.label) + '</text>';
    }
  });
  for (const n of nodes) {
    body += '<rect x="' + x(n) + '" y="' + y(n) + '" width="'
      + boxW + '" height="' + boxH + '" rx="6" fill="none" '
      + 'stroke="currentColor" stroke-width="'
      + (n.current ? '2.5' : '1') + '"'
      + (n.selected && !n.current
        ? ' stroke-dasharray="5 3"' : '') + '/>'
      + '<text x="' + (x(n) + boxW / 2) + '" y="'
      + (y(n) + boxH / 2 + 4) + '" text-anchor="middle" '
      + 'font-size="12" fill="currentColor">'
      + escapeHtml((n.current ? '\u25b6 ' : '') + n.label)
      + '</text>';
  }
  return '<svg class="flowchart" viewBox="0 0 ' + W + ' ' + H
    + '" role="img" aria-label="'
    + escapeHtml(row.text || 'flowchart') + '">' + body + '</svg>';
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
  if (row.kind === 'flowchart') return panelFlowchartHtml(row);
  if (row.kind === 'unsupported') {
    const label = row.text ? row.text + ' \u2014 ' : '';
    return '<p class="dim">' + escapeHtml(label + (row.note || row.node || 'unsupported')) + '</p>';
  }
  const cls = row.bold ? ' class="bold"' : (row.dim ? ' class="dim"' : '');
  return '<p' + cls + '>' + escapeHtml(row.text) + '</p>';
}

function buildPanelHtml(panel, nonce, opts) {
  const o = opts || {};
  const rows = (panel && panel.rows) || [];
  const body = rows.map(panelRowHtml).join('\n');
  const badge = panel && panel.badge
    ? ' <span class="badge">' + escapeHtml(panel.badge) + '</span>' : '';
  const error = panel && panel.error
    ? '<p class="dim">' + escapeHtml(panel.error) + '</p>' : '';
  const notice = o.notice
    ? '<p class="dim">' + escapeHtml(o.notice) + '</p>' : '';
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
    + '</style></head><body>'
    + '<h3>' + escapeHtml(panel && panel.title) + badge + '</h3>'
    + error + notice + body + truncated
    + '<script nonce="' + nonce + '">'
    + (o.hostScript || 'const vscode=acquireVsCodeApi();'
      + 'window.__herdrPost=(m)=>vscode.postMessage(m);')
    + 'document.querySelectorAll("button[data-id]").forEach((b)=>{'
    + 'b.addEventListener("click",()=>(window.__herdrPost||vscode.postMessage)('
    + '{type:"panel-action",id:b.dataset.id}));});'
    + 'document.querySelectorAll("button[data-submit]").forEach((b)=>{'
    + 'b.addEventListener("click",()=>{'
    + 'const f=document.querySelector('
    + '"[data-input=\\""+b.dataset.submit+"\\"]");'
    + '(window.__herdrPost||vscode.postMessage)({type:"panel-input",'
    + 'id:b.dataset.submit,value:f?f.value:""});});});'
    + 'document.querySelectorAll("input[data-input]").forEach((f)=>{'
    + 'f.addEventListener("keydown",(e)=>{'
    + 'if(e.key==="Enter")(window.__herdrPost||vscode.postMessage)({type:"panel-input",'
    + 'id:f.dataset.input,value:f.value});});});'
    + '</script></body></html>';
}


const ROW_KINDS = ['group', 'text', 'button', 'input',
  'image', 'canvas', 'flowchart', 'pty', 'unsupported'];

/** Dispatchable id rule, mirroring headless panel_id_ok. */
function panelIdOk(id) {
  return typeof id === 'string' && id.length > 0
    && id.length <= 128
    && /^[A-Za-z0-9_.:-]+$/.test(id);
}

/**
 * Validate one dispatch message from a renderer/panel.
 * Returns the message or null; unknown types/ids refused.
 */
function validatePanelMessage(msg, allowedIds) {
  if (!msg || typeof msg !== 'object') return null;
  if (msg.type !== 'panel-action' && msg.type !== 'panel-input') {
    return null;
  }
  if (!panelIdOk(msg.id)) return null;
  if (allowedIds && !allowedIds.includes(msg.id)) return null;
  if (msg.type === 'panel-input'
      && typeof msg.value !== 'string') return null;
  return msg.type === 'panel-input'
    ? { type: msg.type, id: msg.id,
        value: msg.value.slice(0, 4096) }
    : { type: msg.type, id: msg.id };
}

/** Collect dispatchable button/input ids from wire rows. */
function dispatchableIds(rows) {
  const ids = [];
  for (const row of rows || []) {
    if (!row || typeof row !== 'object') continue;
    if ((row.kind === 'button' || row.kind === 'input')
        && panelIdOk(row.id)) ids.push(row.id);
    if (row.kind === 'group') {
      ids.push(...dispatchableIds(row.rows));
    }
  }
  return ids;
}

return {
  escapeHtml, panelRowHtml, panelCanvasHtml, panelFlowchartHtml,
  buildPanelHtml,
  ROW_KINDS, panelIdOk, validatePanelMessage,
  dispatchableIds,
};
});
