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
    nodes: [{ label: 'a' }, { label: 'b' }], edges: [] },
  { kind: 'unsupported', node: 'canvas', text: 'clock',
    note: 'not on the panel wire yet' },
];

test('renderer covers all 7 wire rows, escaped', () => {
  const html = R.buildPanelHtml(
    { title: 'T<x>', badge: '3', rows: ALL_ROWS }, 'nonce1');
  assert.ok(!html.includes('<script>alert(1)</script>'));
  assert.ok(html.includes('&lt;script&gt;'));
  assert.ok(html.includes('data-id="inc"'));
  assert.ok(html.includes('data-input="name"'));
  assert.ok(html.includes('data:image/svg+xml;base64,'));
  assert.ok(!html.includes('example.invalid'),
    'remote image src refused, alt only');
  assert.ok(html.includes('flowchart: 2 nodes'));
  assert.ok(html.includes('a · b'), 'flowchart text fallback');
  assert.ok(html.includes('not on the panel wire yet'));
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
