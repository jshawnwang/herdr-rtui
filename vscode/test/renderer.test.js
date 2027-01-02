'use strict';

// Shared renderer + panel.html host tests (refs #692 slice 5).
// Fixture rows only; no VS Code, no browser, no hc.

const { test } = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');

const R = require('../renderer.js');
const H = require('../panel-host.js');

const ALL_ROWS = [
  { kind: 'text', text: '<script>alert(1)</script>', bold: true },
  { kind: 'group', label: 'g<x>', layout: 'row', rows: [
    { kind: 'button', id: 'inc', label: 'In<c' },
    { kind: 'input', id: 'name', value: 'a"b',
      placeholder: 'your <name>', multiline: false, rows: 1 },
  ] },
  { kind: 'image', alt: 'dot',
    src: 'data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=' },
  { kind: 'image', alt: 'remote',
    src: 'https://example.invalid/x.png' },
  { kind: 'flowchart', text: 'flowchart: 2 nodes, 1 edges',
    nodes: [{ id: 'a', label: 'a<x>' }, { id: 'b', label: 'b' }],
    edges: [{ from: 'a', to: 'b', label: 'go>' }] },
  { kind: 'canvas', title: 'clock<x>', view_w: 100, view_h: 50,
    bg: '#000', dropped: 2, shapes: [
      { type: 'line', x1: 0, y1: 0, x2: 100, y2: 50,
        fg: 'red', width: 2 },
      { type: 'circle', cx: 50, cy: 25, r: 10, fg: '#0f0' },
      { type: 'points', points: [[1, 2], [3, 4]], fg: 'blue' },
    ] },
  { kind: 'pty', terminal: 'term<x>', title: 'shell',
    lines: ['ls <x>', 'ok & done'], truncated_lines: 3,
    note: 'read-only snapshot' },
  { kind: 'unsupported', node: 'widget', text: 'clock',
    note: 'not on the panel wire yet' },
];

test('renderer covers all 9 wire rows, escaped', () => {
  const html = R.buildPanelHtml(
    { title: 'T<x>', badge: '3', rows: ALL_ROWS }, 'nonce1');
  assert.ok(!html.includes('<script>alert(1)</script>'));
  assert.ok(html.includes('&lt;script&gt;'));
  assert.ok(html.includes('data-id="inc"'));
  assert.ok(html.includes('data-input="name"'));
  assert.ok(html.includes('data:image/svg+xml;base64,'));
  assert.ok(!html.includes('example.invalid'),
    'remote image src refused, alt only');
  assert.ok(html.includes('<svg class="flowchart"'),
    'flowchart painted as SVG');
  assert.ok(html.includes('a&lt;x&gt;'), 'node label escaped');
  assert.ok(html.includes('go&gt;'), 'edge label escaped');
  assert.ok(!html.includes('a<x>'));
  assert.ok(html.includes('not on the panel wire yet'));
  assert.ok(html.includes('<svg class="canvas"'));
  assert.ok(html.includes('aria-label="clock&lt;x&gt;"'));
  assert.ok(html.includes('stroke="#ff0000"'), 'named color mapped');
  assert.ok(html.includes('2 canvas shape(s) not on the panel wire'));
  assert.ok(html.includes('<pre class="pty">ls &lt;x&gt;'));
  assert.ok(html.includes('ok &amp; done'));
  assert.ok(html.includes('earlier lines truncated'));
  assert.ok(!html.includes('term<x>'), 'pty head escaped');
  assert.ok(html.includes("img-src data:"));
  assert.ok(html.includes("script-src 'nonce-nonce1'"));
  const script = html.match(/<script[^>]*>([\s\S]*)<\/script>/)[1];
  new Function(script); // generated script parses
});

test('dispatchable ids + message validation allowlist', () => {
  assert.deepStrictEqual(
    R.dispatchableIds(ALL_ROWS), ['inc', 'name']);
  assert.deepStrictEqual(
    R.validatePanelMessage(
      { type: 'panel-action', id: 'inc' }, ['inc']),
    { type: 'panel-action', id: 'inc' });
  assert.strictEqual(R.validatePanelMessage(
    { type: 'panel-action', id: 'evil' }, ['inc']), null);
  assert.strictEqual(R.validatePanelMessage(
    { type: 'panel-action', id: 'a b' }, null), null);
  assert.strictEqual(R.validatePanelMessage(
    { type: 'exec', id: 'inc' }, ['inc']), null);
  const input = R.validatePanelMessage(
    { type: 'panel-input', id: 'name', value: 'x'.repeat(5000) },
    ['name']);
  assert.strictEqual(input.value.length, 4096);
});

test('panel.html validation refuses remote code by name', () => {
  assert.deepStrictEqual(
    H.validatePanelHtml('<p>ok</p><script>1</script>'), []);
  for (const [html, needle] of [
    ['<script src="https://x.invalid/a.js"></script>',
      'external script src'],
    ['<link href="x.css">', 'external stylesheet link'],
    ['<img src="//x.invalid/a.png">', 'remote media src'],
    ['<style>@import "x.css";</style>', 'css @import'],
    ['<a href="javascript:alert(1)">x</a>', 'javascript: href'],
    ['<script>fetch("/x")</script>', 'network API'],
    ['', 'empty panel.html'],
  ]) {
    assert.ok(H.validatePanelHtml(html)
      .some((r) => r.includes(needle)), html);
  }
});

test('panel host sandboxes, injects SDK, allowlists bridge', () => {
  const sdk = fs.readFileSync(
    path.join(__dirname, '..', 'panel-sdk.js'), 'utf8');
  const example = fs.readFileSync(path.join(
    __dirname, '..', 'examples', 'example-panel-html',
    'panel.html'), 'utf8');
  assert.deepStrictEqual(H.validatePanelHtml(example), []);
  const html = H.buildPanelHostHtml(
    example, sdk, 'nonce2', ['panel_increment']);
  assert.ok(html.includes('sandbox="allow-scripts"'));
  assert.ok(!html.includes('allow-same-origin'));
  assert.ok(html.includes('panel_increment'));
  assert.ok(html.includes('herdrPanel'),
    'SDK bridge present in srcdoc');
  // srcdoc inherits embedder CSP: a nonce-only outer
  // script-src blocks author inline script (code-server
  // finding, refs #770), so outer CSP is unsafe-inline
  // and confinement is sandbox + inner default-src.
  assert.ok(html.includes("script-src 'unsafe-inline'"));
  assert.ok(!html.includes("script-src 'nonce-"));
  assert.ok(html.includes('panel-ready'),
    'host ready handshake for the initial snapshot');
  const refused = H.buildPanelHostHtml(
    '<script src="https://x.invalid/a.js"></script>',
    sdk, 'n', []);
  assert.ok(refused.includes('panel.html refused'));
  assert.ok(refused.includes('external script src'));
});

test('panel verdict label: fallback vs Partial webview-only', () => {
  assert.ok(H.panelVerdictLabel(true).includes('fallback'));
  assert.ok(H.panelVerdictLabel(false)
    .startsWith('Partial (webview-only'));
});

test('standalone web client uses shared renderer + CSP', () => {
  const page = fs.readFileSync(
    path.join(__dirname, '..', 'web', 'index.html'), 'utf8');
  assert.ok(page.includes('../renderer.js'));
  assert.ok(page.includes('Content-Security-Policy'));
  assert.ok(page.includes('validatePanelMessage'));
  assert.ok(page.includes('sandbox="allow-scripts"'));
});

test('canvas caps render honest note, never partial drawing', () => {
  const many = Array.from({ length: 513 }, () => (
    { type: 'line', x1: 0, y1: 0, x2: 1, y2: 1 }));
  const overShapes = R.panelCanvasHtml(
    { title: 'big', view_w: 10, view_h: 10, shapes: many });
  assert.ok(overShapes.includes('canvas over the panel cap'));
  assert.ok(overShapes.includes('513 shapes'));
  assert.ok(!overShapes.includes('<svg'), 'no partial drawing');
  const pts = Array.from({ length: 8193 }, () => [0, 0]);
  const overPoints = R.panelCanvasHtml(
    { view_w: 10, view_h: 10,
      shapes: [{ type: 'points', points: pts }] });
  assert.ok(overPoints.includes('8193 points'));
  assert.ok(!overPoints.includes('<svg'));
});

test('canvas re-validates colors and numbers', () => {
  const html = R.panelCanvasHtml({
    title: 'x" onload="evil', view_w: 99999, view_h: -5,
    bg: 'red;}</style><script>alert(1)</script>',
    shapes: [
      { type: 'rect', x: -10, y: 'nope', w: 1e9, h: 5,
        fg: 'url(javascript:evil)', width: 999 },
      { type: 'path', fill: true, fg: 'green',
        subpaths: [[[0, 0], [10, 10], [10, 0]]] },
      { type: 'bogus', fg: 'red' },
      null,
    ],
  });
  assert.ok(!html.includes('<script>alert(1)'));
  assert.ok(!html.includes('javascript:'));
  assert.ok(!html.includes('onload="evil'));
  assert.ok(html.includes('viewBox="0 0 1000 1"'),
    'view clamped');
  assert.ok(html.includes('stroke="currentColor"'),
    'unknown color falls back');
  assert.ok(html.includes('fill="#008000"'), 'path fill mapped');
});

test('pty snapshot escaping, empty, and no-input note', () => {
  const html = R.panelRowHtml({
    kind: 'pty', terminal: 't<1>',
    lines: ['<script>alert(1)</script>', 'a & b'],
  });
  assert.ok(!html.includes('<script>alert(1)</script>'));
  assert.ok(html.includes('&lt;script&gt;'));
  assert.ok(html.includes('pty: t&lt;1&gt;'));
  assert.ok(html.includes('open the terminal to type'),
    'default no-input note');
  const empty = R.panelRowHtml({ kind: 'pty', lines: [] });
  assert.ok(empty.includes('(no output yet)'));
  assert.ok(!empty.includes('truncated'));
});

test('flowchart layered layout, caps, and text fallback', () => {
  const html = R.panelFlowchartHtml({
    text: 'flow',
    nodes: [
      { id: 'a', label: 'A', selected: true },
      { id: 'b', label: 'B', current: true },
      { id: 'c', label: 'C' }, { id: 'd', label: 'D' },
    ],
    edges: [
      { from: 'a', to: 'b' }, { from: 'a', to: 'c' },
      { from: 'b', to: 'd' }, { from: 'c', to: 'd' },
      { from: 'a', to: 'missing' }, { from: 'a', to: 'a' },
    ],
  });
  assert.ok(html.includes('<svg class="flowchart"'));
  assert.equal((html.match(/<rect/g) || []).length, 4);
  assert.equal((html.match(/<line/g) || []).length, 4,
    'unknown/self edges dropped');
  assert.ok(html.includes('\u25b6 B'), 'current marker (refs #778)');
  assert.ok(html.includes('stroke-dasharray'), 'selected ring distinct');
  assert.ok(html.includes('viewBox="0 0 582 110"'),
    '3 layers x 2 rows deterministic size');
  const many = Array.from({ length: 65 }, (_, i) => (
    { id: 'n' + i, label: 'n' + i }));
  const over = R.panelFlowchartHtml(
    { text: 'big flow', nodes: many, edges: [] });
  assert.ok(!over.includes('<svg'), 'over cap: no partial painting');
  assert.ok(over.includes('big flow'), 'honest text fallback');
  const empty = R.panelFlowchartHtml(
    { text: 'no nodes', nodes: [], edges: [] });
  assert.ok(empty.includes('no nodes'));
  const cycle = R.panelFlowchartHtml({
    nodes: [{ id: 'a', label: 'A' }, { id: 'b', label: 'B' }],
    edges: [{ from: 'a', to: 'b' }, { from: 'b', to: 'a' }],
  });
  assert.ok(cycle.includes('<svg'), 'cycle bounded, still paints');
  // Loop/back edge (refs #848): start -> check ->
  // decision -retry-> check + staggered rows below.
  // Forward columns only (5), retry as labelled return
  // lane under the boxes, height grows by the lane only.
  const loop = R.panelFlowchartHtml({
    text: 'loop',
    nodes: [
      { id: 'start', label: 'Collect inputs' },
      { id: 'check', label: 'Preflight check' },
      { id: 'decision', label: 'Fix or stop?' },
      { id: 'left', label: 'Branch left' },
      { id: 'right', label: 'Branch right' },
      { id: 'leafL', label: 'Leaf left' },
      { id: 'leafR', label: 'Leaf right' },
    ],
    edges: [
      { from: 'start', to: 'check' },
      { from: 'check', to: 'decision' },
      { from: 'decision', to: 'check', label: 'retry' },
      { from: 'decision', to: 'left', label: 'yes' },
      { from: 'decision', to: 'right', label: 'no' },
      { from: 'left', to: 'leafL' },
      { from: 'right', to: 'leafR' },
    ],
  });
  assert.ok(loop.includes('retry \u21a9'), 'return label');
  assert.equal((loop.match(/<path/g) || []).length, 1,
    'one side return path');
  const vb = loop.match(/viewBox="0 0 (\d+) (\d+)"/);
  assert.equal(Number(vb[1]), 10 * 2 + 5 * 150 + 4 * 56,
    'width = 5 forward columns, no loop columns');
  assert.equal(Number(vb[2]), 10 * 2 + 2 * 36 + 18 + 24,
    'height = 2 rows + one return lane');
});
