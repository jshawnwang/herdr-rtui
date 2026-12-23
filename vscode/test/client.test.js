'use strict';

// Unit tests for the headless client half of the extension (refs #620).
// Fake Unix socket server in a tmp dir; no VS Code, no hc.

const { test } = require('node:test');
const assert = require('node:assert');
const net = require('net');
const fs = require('fs');
const os = require('os');
const path = require('path');

const {
  HeadlessClient, defaultSocketPath, statusIconName, buildTree, blockedCount,
} = require('../extension.js');

function snapshotFixture(panes) {
  return {
    type: 'snapshot', version: 1, live: true, source: 'fake',
    machines: [{ id: 'local', label: 'local', status: 'local', panes: panes.length, agents: 0 }],
    spaces: [{ id: 'local/dir:/tmp/proj', label: '~/proj', machine: 'local', dir: '/tmp/proj', panes: panes.length }],
    panes,
    handover: null,
  };
}

const PANE = {
  address: 't1', label: 'shell', cwd: '/tmp/proj', status: null,
  machine: 'local', space: 'local/dir:/tmp/proj', agent: null,
};

/**
 * Start a fake headless server. handler(msg, reply, socket) decides
 * replies; default answers hello + snapshot and errors unknown verbs.
 */
async function fakeServer(handler) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'hr-vscode-test-'));
  const socketPath = path.join(dir, 'h.sock');
  const sockets = new Set();
  const server = net.createServer((socket) => {
    sockets.add(socket);
    socket.setEncoding('utf8');
    let buffer = '';
    const reply = (obj) => socket.write(JSON.stringify(obj) + '\n');
    socket.on('data', (chunk) => {
      buffer += chunk;
      let idx;
      while ((idx = buffer.indexOf('\n')) >= 0) {
        const line = buffer.slice(0, idx);
        buffer = buffer.slice(idx + 1);
        if (!line.trim()) continue;
        const msg = JSON.parse(line);
        if (handler && handler(msg, reply, socket)) continue;
        if (msg.type === 'hello') {
          reply({ id: msg.id, type: 'hello', version: 1, capabilities: ['snapshot', 'events', 'notify'], read_only: true, future_field: 1 });
        } else if (msg.type === 'snapshot') {
          reply(Object.assign({ id: msg.id }, snapshotFixture([PANE])));
        } else {
          reply({ id: msg.id, type: 'error', error: 'unknown verb: ' + msg.type });
        }
      }
    });
    socket.on('close', () => sockets.delete(socket));
  });
  await new Promise((resolve) => server.listen(socketPath, resolve));
  return {
    socketPath,
    sockets,
    async close() {
      for (const s of sockets) s.destroy();
      await new Promise((resolve) => server.close(resolve));
      fs.rmSync(dir, { recursive: true, force: true });
    },
  };
}

function waitFor(fn, timeoutMs) {
  const deadline = Date.now() + (timeoutMs || 3000);
  return new Promise((resolve, reject) => {
    const tick = () => {
      const value = fn();
      if (value) resolve(value);
      else if (Date.now() > deadline) reject(new Error('waitFor timed out'));
      else setTimeout(tick, 10);
    };
    tick();
  });
}

test('hello + snapshot parse, unknown reply fields ignored', async () => {
  const server = await fakeServer();
  const snapshots = [];
  const client = new HeadlessClient({
    socketPath: server.socketPath, reconnect: false,
    onSnapshot: (s) => snapshots.push(s),
  });
  try {
    client.connect();
    await waitFor(() => snapshots.length === 1);
    assert.strictEqual(client.state, 'connected');
    assert.strictEqual(client.hello.read_only, true);
    assert.strictEqual(snapshots[0].live, true);
    assert.strictEqual(snapshots[0].panes[0].address, 't1');
    const roots = buildTree(snapshots[0]);
    assert.strictEqual(roots.length, 1);
    assert.strictEqual(roots[0].panes[0].label, 'shell');
    assert.strictEqual(blockedCount(snapshots[0]), 0);
  } finally {
    client.dispose();
    await server.close();
  }
});

test('snapshot.invalidated triggers a debounced re-snapshot', async () => {
  let snapshotRequests = 0;
  const server = await fakeServer((msg, reply, socket) => {
    if (msg.type === 'snapshot') {
      snapshotRequests += 1;
      reply(Object.assign({ id: msg.id }, snapshotFixture([PANE])));
      if (snapshotRequests === 1) {
        // Burst of invalidations must coalesce into one re-snapshot.
        setTimeout(() => {
          socket.write(JSON.stringify({ type: 'event', event: 'snapshot.invalidated' }) + '\n');
          socket.write(JSON.stringify({ type: 'event', event: 'snapshot.invalidated' }) + '\n');
          socket.write(JSON.stringify({ type: 'event', event: 'snapshot.invalidated' }) + '\n');
        }, 20);
      }
      return true;
    }
    return false;
  });
  const client = new HeadlessClient({
    socketPath: server.socketPath, reconnect: false, debounceMs: 30,
  });
  try {
    client.connect();
    await waitFor(() => snapshotRequests >= 2);
    await new Promise((r) => setTimeout(r, 120));
    assert.strictEqual(snapshotRequests, 2, 'burst coalesced to one extra snapshot');
  } finally {
    client.dispose();
    await server.close();
  }
});

test('notify event reaches the callback', async () => {
  const server = await fakeServer((msg, reply, socket) => {
    if (msg.type === 'snapshot') {
      reply(Object.assign({ id: msg.id }, snapshotFixture([PANE])));
      setTimeout(() => {
        socket.write(JSON.stringify({
          type: 'event', event: 'notify', pane: 't2', status: 'blocked', label: 'claude',
        }) + '\n');
      }, 20);
      return true;
    }
    return false;
  });
  const notes = [];
  const client = new HeadlessClient({
    socketPath: server.socketPath, reconnect: false,
    onNotify: (e) => notes.push(e),
  });
  try {
    client.connect();
    await waitFor(() => notes.length === 1);
    assert.strictEqual(notes[0].pane, 't2');
    assert.strictEqual(notes[0].label, 'claude');
    assert.strictEqual(notes[0].status, 'blocked');
  } finally {
    client.dispose();
    await server.close();
  }
});

test('unknown verb error reply rejects and is surfaced', async () => {
  const server = await fakeServer();
  const errors = [];
  const client = new HeadlessClient({
    socketPath: server.socketPath, reconnect: false,
    onError: (e) => errors.push(e),
  });
  try {
    client.connect();
    await waitFor(() => client.state === 'connected' && client.snapshot);
    await assert.rejects(client.request('send', { text: 'hi' }), /unknown verb: send/);
    assert.ok(errors.some((e) => /unknown verb: send/.test(e.message)));
    // Connection survives an error reply.
    const snap = await client.refresh();
    assert.strictEqual(snap.type, 'snapshot');
  } finally {
    client.dispose();
    await server.close();
  }
});

test('partial-line chunking and malformed line do not crash', async () => {
  const server = await fakeServer((msg, reply, socket) => {
    if (msg.type === 'snapshot') {
      const line = JSON.stringify(Object.assign({ id: msg.id }, snapshotFixture([PANE]))) + '\n';
      socket.write('this is not json\n');
      socket.write(line.slice(0, 17));
      setTimeout(() => socket.write(line.slice(17, 60)), 10);
      setTimeout(() => socket.write(line.slice(60)), 20);
      return true;
    }
    return false;
  });
  const errors = [];
  const snapshots = [];
  const client = new HeadlessClient({
    socketPath: server.socketPath, reconnect: false,
    onError: (e) => errors.push(e),
    onSnapshot: (s) => snapshots.push(s),
  });
  try {
    client.connect();
    await waitFor(() => snapshots.length === 1);
    assert.strictEqual(snapshots[0].panes[0].address, 't1');
    assert.ok(errors.some((e) => /malformed line/.test(e.message)));
    assert.strictEqual(client.state, 'connected');
  } finally {
    client.dispose();
    await server.close();
  }
});

test('disconnect state, then reconnect after server returns', async () => {
  const server = await fakeServer();
  const states = [];
  const client = new HeadlessClient({
    socketPath: server.socketPath,
    reconnectMinMs: 30, reconnectMaxMs: 60,
    onState: (s) => states.push(s),
  });
  try {
    client.connect();
    await waitFor(() => client.state === 'connected' && client.snapshot);
    // Server drops every client; client must notice and try again.
    for (const s of server.sockets) s.destroy();
    await waitFor(() => states.includes('disconnected'));
    // Reconnect succeeds against the same listening socket.
    await waitFor(() => client.state === 'connected' && client.snapshot);
  } finally {
    client.dispose();
    await server.close();
  }
});

test('missing socket: disconnected, error surfaced, dispose stops retries', async () => {
  const errors = [];
  const client = new HeadlessClient({
    socketPath: path.join(os.tmpdir(), 'hr-vscode-no-such-sock-' + process.pid + '.sock'),
    reconnectMinMs: 20, reconnectMaxMs: 40,
    onError: (e) => errors.push(e),
  });
  client.connect();
  await waitFor(() => errors.length >= 1 && client.state === 'disconnected');
  client.dispose();
  const seen = errors.length;
  await new Promise((r) => setTimeout(r, 120));
  assert.strictEqual(errors.length, seen, 'no retries after dispose');
});

test('defaultSocketPath mirrors the server derivation', () => {
  assert.strictEqual(
    defaultSocketPath('default', { XDG_RUNTIME_DIR: '/run/user/1000' }),
    '/run/user/1000/herdr-rtui/default.sock');
  assert.strictEqual(
    defaultSocketPath('work', { XDG_STATE_HOME: '/home/u/.state' }),
    '/home/u/.state/herdr-rtui/work.sock');
  assert.strictEqual(
    defaultSocketPath('', { HOME: '/home/u' }),
    '/home/u/.local/state/herdr-rtui/default.sock');
  assert.strictEqual(
    defaultSocketPath(null, { XDG_RUNTIME_DIR: '', HOME: '/home/u' }),
    '/home/u/.local/state/herdr-rtui/default.sock');
});

test('status icon mapping', () => {
  assert.strictEqual(statusIconName('blocked'), 'warning');
  assert.strictEqual(statusIconName('working'), 'sync');
  assert.strictEqual(statusIconName('idle'), 'pass');
  assert.strictEqual(statusIconName('done'), 'pass');
  assert.strictEqual(statusIconName('error'), 'error');
  assert.strictEqual(statusIconName(null), 'circle-outline');
  assert.strictEqual(statusIconName('whatever'), 'circle-outline');
});

test('buildTree keeps orphan panes visible', () => {
  const roots = buildTree(snapshotFixture([
    PANE,
    Object.assign({}, PANE, { address: 't9', space: 'local/dir:/elsewhere' }),
  ]));
  assert.strictEqual(roots.length, 2);
  assert.strictEqual(roots[1].space.label, '(unknown space)');
  assert.strictEqual(roots[1].panes[0].address, 't9');
});
