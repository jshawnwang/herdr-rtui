'use strict';

// panel.html host (refs #692 slice 5): opt-in escape hatch
// beside the declarative renderer. The author maintains
// panel.html; hr maintains this host. Rules, enforced here:
// - no remote code: external src/href, @import, url(http…)
//   and javascript: URLs are refused by name;
// - sandboxed iframe (allow-scripts only, never
//   allow-same-origin), CSP default-src 'none', img data:;
// - no token/socket/host object reaches panel JS; the SDK
//   bridge (panel-sdk.js) is the only surface;
// - postMessage actions validated against the mod's
//   dispatchable ids (declarative tree), then forwarded
//   through existing panel-action/panel-input dispatch;
// - a mod with panel.html but no declarative fallback is
//   labelled Partial / webview-only, never universal Full.

const { escapeHtml, validatePanelMessage } =
  require('./renderer.js');

const REMOTE_PATTERNS = [
  [/<script[^>]+\bsrc\s*=/i, 'external script src'],
  [/<link[^>]+\bhref\s*=/i, 'external stylesheet link'],
  [/<(?:img|iframe|audio|video|source)[^>]+\bsrc\s*=\s*["']?(?:https?:)?\/\//i,
    'remote media src'],
  [/@import\b/i, 'css @import'],
  [/url\(\s*["']?(?:https?:)?\/\//i, 'remote css url()'],
  [/\bhref\s*=\s*["']\s*javascript:/i, 'javascript: href'],
  [/\bfetch\s*\(|XMLHttpRequest|WebSocket|EventSource/,
    'network API (fetch/XHR/WebSocket/EventSource)'],
];

/** Validate author panel.html; returns refusal names []. */
function validatePanelHtml(html) {
  const refusals = [];
  const text = String(html == null ? '' : html);
  if (!text.trim()) refusals.push('empty panel.html');
  if (text.length > 256 * 1024) {
    refusals.push('panel.html over 256KiB cap');
  }
  for (const [pattern, name] of REMOTE_PATTERNS) {
    if (pattern.test(text)) refusals.push(name);
  }
  return refusals;
}

/**
 * Verdict label for a panel.html mod: declarative fallback
 * present = Compatible path; absent = Partial/webview-only.
 */
function panelVerdictLabel(hasDeclarativeFallback) {
  return hasDeclarativeFallback
    ? 'panel.html + declarative fallback'
    : 'Partial (webview-only, no declarative fallback)';
}

/**
 * Host page embedding author panel.html in a sandboxed
 * srcdoc iframe with the SDK injected. `sdkSource` is the
 * panel-sdk.js text; `allowedIds` from dispatchableIds().
 * Bridge script forwards only validated messages to
 * window.__herdrPost (host-provided) or vscode.postMessage.
 */
function buildPanelHostHtml(panelHtml, sdkSource, nonce,
    allowedIds, opts) {
  const label = opts && opts.label ? String(opts.label) : '';
  const refusals = validatePanelHtml(panelHtml);
  if (refusals.length) {
    return '<!DOCTYPE html><html><body><p>panel.html '
      + 'refused: ' + escapeHtml(refusals.join(', '))
      + '</p></body></html>';
  }
  const inner = '<!DOCTYPE html><html><head>'
    + '<meta charset="utf-8">'
    + '<meta http-equiv="Content-Security-Policy" content="'
    + "default-src 'none'; img-src data:; "
    + "style-src 'unsafe-inline'; script-src 'unsafe-inline'"
    + '"></head><body>'
    + '<script>' + String(sdkSource || '') + '<\/script>'
    + String(panelHtml)
    + '</body></html>';
  const bridge = 'let vscodeApi=null;'
    + 'try{vscodeApi=acquireVsCodeApi();}catch(_){}'
    + 'if(vscodeApi)window.__vscode=vscodeApi;'
    + 'const allowed='
    + JSON.stringify(allowedIds || []) + ';'
    + 'const frame=document.getElementById("panel");'
    + 'let lastSnapshot=null;'
    + 'const pushSnapshot=(panel)=>{lastSnapshot=panel;'
    + 'if(frame.contentWindow)frame.contentWindow.postMessage('
    + '{herdrPanel:1,type:"snapshot",panel},"*");};'
    + 'frame.addEventListener("load",()=>{'
    + 'if(lastSnapshot)pushSnapshot(lastSnapshot);});'
    + 'window.addEventListener("message",(e)=>{'
    + 'const m=e.data;'
    + 'if(e.source!==frame.contentWindow){'
    + 'if(m&&m.type==="snapshot"&&m.panel)pushSnapshot(m.panel);'
    + 'return;}'
    + 'if(!m||m.herdrPanel!==1)return;'
    + 'if(m.type!=="panel-action"&&m.type!=="panel-input")return;'
    + 'if(!allowed.includes(m.id))return;'
    + 'const out=m.type==="panel-input"'
    + '?{type:m.type,id:m.id,value:String(m.value||"").slice(0,4096)}'
    + ':{type:m.type,id:m.id};'
    + 'if(window.__herdrPost)window.__herdrPost(out);'
    + 'else if(window.__vscode)window.__vscode.postMessage(out);'
    + '});'
    + 'window.__herdrSnapshot=pushSnapshot;'
    + 'if(vscodeApi)vscodeApi.postMessage({type:"panel-ready"});';
  // Outer CSP must allow inline script/style: a srcdoc
  // iframe inherits the embedder CSP on top of its own
  // meta CSP, and author inline script/style is the
  // panel.html feature (a nonce here blocks it — found
  // in code-server, refs #770). Confinement is the
  // sandbox (opaque origin) + inner default-src 'none';
  // host-page markup is ours with author html escaped
  // into the srcdoc attribute. `nonce` kept in the
  // signature for callers; no longer emitted.
  void nonce;
  return '<!DOCTYPE html><html><head><meta charset="utf-8">'
    + '<meta http-equiv="Content-Security-Policy" content="'
    + "default-src 'none'; frame-src 'self' data:; "
    + "script-src 'unsafe-inline'; "
    + "style-src 'unsafe-inline'\">"
    + '<style>'
    + 'html,body{margin:0;height:100%}'
    + 'body{display:flex;flex-direction:column}'
    + '.label{padding:6px 12px;opacity:.75;font-family:system-ui,sans-serif;font-size:12px}'
    + 'iframe{border:0;width:100%;flex:1}</style>'
    + '</head><body>'
    + (label
      ? '<div class="label">' + escapeHtml(label) + '</div>' : '')
    + '<iframe id="panel" sandbox="allow-scripts" srcdoc="'
    + escapeHtml(inner) + '"></iframe>'
    + '<script>' + bridge
    + '<\/script></body></html>';
}

module.exports = {
  validatePanelHtml, panelVerdictLabel,
  buildPanelHostHtml, validatePanelMessage,
};
