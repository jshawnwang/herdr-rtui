'use strict';

// Unit tests for the headless client half of the extension (refs #620, #626).
// Fake Unix socket server in a tmp dir; no VS Code, no hc.

const { test } = require('node:test');
const assert = require('node:assert');
const net = require('net');
const fs = require('fs');
const os = require('os');
const path = require('path');

const {
  HeadlessClient, defaultSocketPath, statusIconName, buildTree, blockedCount,
  sortPanesForPick, buildSelectionPayload, buildModRows, modDescription, modVerdictLabel, modRef,
  escapeHtml, buildPanelHtml, renderPanel,
} = require('../extension.js');

function snapshotFixture(panes) {
  return {
    type: 'snapshot', version: 1, live: true, source: 'fake',
    machines: [{ id: 'local', label: 'local', status: 'local', panes: panes.length, agents: 0 }],
    spaces: [{ id: 'local/dir:/tmp/proj', label: '~/proj', machine: 'local', dir: '/tmp/proj', panes: panes.length }],
    panes,
    frontend: { name: 'vscode', focus: 't1', space: 'local/dir:/tmp/proj' },
    handover: null,
  };
}

const PANE = {
  address: 't1', label: 'shell', cwd: '/tmp/proj', status: null,
  machine: 'local', space: 'local/dir:/tmp/proj', agent: null,
};

/**
 * Start a fake headless server. handler(msg, reply, socket) decides
 * replies; default answers hello + snapshot + the #626 command verbs
 * with ok replies and errors unknown verbs. Every request the client
 * sends is recorded in `received` for exact-shape assertions.
 */
async function fakeServer(handler) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'hr-vscode-test-'));
  const socketPath = path.join(dir, 'h.sock');
  const sockets = new Set();
  const received = [];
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
        received.push(msg);
        if (handler && handler(msg, reply, socket)) continue;
        if (msg.type === 'hello') {
          reply({
            id: msg.id, type: 'hello', version: 1, read_only: false, future_field: 1,
            capabilities: ['snapshot', 'events', 'notify', 'focus', 'ask', 'send', 'handover', 'space', 'open-terminal', 'mods', 'panel'],
          });
        } else if (msg.type === 'snapshot') {
          reply(Object.assign({ id: msg.id }, snapshotFixture([PANE])));
        } else if (msg.type === 'focus') {
          reply({ id: msg.id, type: 'ok', verb: 'focus', pane: msg.pane });
        } else if (msg.type === 'space') {
          reply({ id: msg.id, type: 'ok', verb: 'space', space: msg.space });
        } else if (msg.type === 'ask') {
          reply({ id: msg.id, type: 'ok', verb: 'ask', pane: msg.pane || 't-master', label: msg.pane ? undefined : 'master' });
        } else if (msg.type === 'send') {
          reply({ id: msg.id, type: 'ok', verb: 'send', pane: msg.pane });
        } else if (msg.type === 'handover') {
          reply({
            id: msg.id, type: 'ok', verb: 'handover',
            handover: msg.action === 'request'
              ? { pane: msg.pane, owner: 'vscode', since: 1700000000 }
              : null,
          });
        } else if (msg.type === 'mod') {
          if (msg.mod === 'nope') reply({ id: msg.id, type: 'error', error: 'mod: unknown mod nope' });
          else if (msg.action === 'panel' || msg.action === 'panel-action' || msg.action === 'panel-input') {
            reply({ id: msg.id, type: 'ok', verb: 'mod', action: msg.action,
              mod: msg.mod, badge: msg.action === 'panel-action' ? '1' : null,
              panel: { mod: msg.mod, title: 'Panel', badge: null, truncated: false,
                rows: [{ kind: 'text', text: 'count: ' + (msg.action === 'panel-action' ? 1 : 0) },
                       { kind: 'button', id: 'inc', label: 'Increment' }] } });
          } else reply({ id: msg.id, type: 'ok', verb: 'mod', action: 'open', mod: msg.mod, pane: null });
        } else if (msg.type === 'open-terminal') {
          reply({ id: msg.id, type: 'ok', verb: 'open-terminal', pane: 't9', note: 'opened in space' });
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
    received,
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
    assert.strictEqual(client.hello.read_only, false);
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
    await assert.rejects(client.request('frobnicate', { text: 'hi' }), /unknown verb: frobnicate/);
    assert.ok(errors.some((e) => /unknown verb: frobnicate/.test(e.message)));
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

/** Requests the client sent, ids stripped, optionally from an offset. */
function shapes(received, from) {
  return received.slice(from || 0).map((msg) => {
    const copy = Object.assign({}, msg);
    delete copy.id;
    return copy;
  });
}

test('hello advertises the command capabilities', async () => {
  const server = await fakeServer();
  const client = new HeadlessClient({ socketPath: server.socketPath, reconnect: false });
  try {
    client.connect();
    await waitFor(() => client.state === 'connected' && client.snapshot);
    const hello = server.received.find((m) => m.type === 'hello');
    assert.deepStrictEqual(hello.capabilities, [
      'snapshot', 'events', 'notify',
      'focus', 'ask', 'send', 'handover', 'space', 'open-terminal', 'mods', 'panel',
    ]);
    assert.strictEqual(client.focusedPane, 't1');
    assert.strictEqual(client.space, 'local/dir:/tmp/proj');
    assert.strictEqual(client.handover, null);
  } finally {
    client.dispose();
    await server.close();
  }
});

test('command methods send exact verb shapes and resolve', async () => {
  const server = await fakeServer();
  const client = new HeadlessClient({ socketPath: server.socketPath, reconnect: false });
  try {
    client.connect();
    await waitFor(() => client.state === 'connected' && client.snapshot);
    let mark = server.received.length;

    // focus / space / handover / open-terminal refresh after success.
    let reply = await client.focus('t2');
    assert.strictEqual(reply.type, 'ok');
    assert.strictEqual(reply.verb, 'focus');
    assert.deepStrictEqual(shapes(server.received, mark), [
      { type: 'focus', pane: 't2' },
      { type: 'snapshot' },
    ]);
    mark = server.received.length;

    reply = await client.switchSpace('local/dir:/tmp/other');
    assert.strictEqual(reply.verb, 'space');
    assert.deepStrictEqual(shapes(server.received, mark), [
      { type: 'space', action: 'switch', space: 'local/dir:/tmp/other' },
      { type: 'snapshot' },
    ]);
    mark = server.received.length;

    reply = await client.handoverRequest('t2');
    assert.strictEqual(reply.verb, 'handover');
    assert.deepStrictEqual(shapes(server.received, mark), [
      { type: 'handover', action: 'request', pane: 't2' },
      { type: 'snapshot' },
    ]);
    mark = server.received.length;

    reply = await client.handoverRelease();
    assert.strictEqual(reply.handover, null);
    assert.deepStrictEqual(shapes(server.received, mark), [
      { type: 'handover', action: 'release' },
      { type: 'snapshot' },
    ]);
    mark = server.received.length;

    reply = await client.openTerminal('/tmp/proj', 'local/dir:/tmp/proj');
    assert.strictEqual(reply.pane, 't9');
    assert.strictEqual(reply.note, 'opened in space');
    assert.deepStrictEqual(shapes(server.received, mark), [
      { type: 'open-terminal', cwd: '/tmp/proj', space: 'local/dir:/tmp/proj' },
      { type: 'snapshot' },
    ]);
    mark = server.received.length;

    // Omitted cwd/space stay omitted so the server can fall back.
    await client.openTerminal();
    assert.deepStrictEqual(shapes(server.received, mark), [
      { type: 'open-terminal' },
      { type: 'snapshot' },
    ]);
    mark = server.received.length;

    // ask / send do not refresh; invalidation will come from the server.
    reply = await client.ask('what is blocked?', 't2');
    assert.strictEqual(reply.verb, 'ask');
    assert.strictEqual(reply.pane, 't2');
    assert.deepStrictEqual(shapes(server.received, mark), [
      { type: 'ask', text: 'what is blocked?', pane: 't2' },
    ]);
    mark = server.received.length;

    // No pane = master agent, resolved by the server; key omitted.
    reply = await client.ask('status?');
    assert.strictEqual(reply.pane, 't-master');
    assert.deepStrictEqual(shapes(server.received, mark), [
      { type: 'ask', text: 'status?' },
    ]);
    mark = server.received.length;

    reply = await client.send({ pane: 't2', kind: 'text', text: 'hello' });
    assert.strictEqual(reply.verb, 'send');
    await client.send({ pane: 't2', kind: 'file', path: '/tmp/proj/a.rs' });
    await client.send(Object.assign(
      { pane: 't2' }, buildSelectionPayload('/tmp/proj/a.rs', 'let x = 1;', { start: 3, end: 5 })));
    assert.deepStrictEqual(shapes(server.received, mark), [
      { type: 'send', pane: 't2', kind: 'text', text: 'hello' },
      { type: 'send', pane: 't2', kind: 'file', path: '/tmp/proj/a.rs' },
      {
        type: 'send', pane: 't2', kind: 'selection',
        path: '/tmp/proj/a.rs', text: 'let x = 1;', range: { start: 3, end: 5 },
      },
    ]);
  } finally {
    client.dispose();
    await server.close();
  }
});

test('command error reply rejects with the server reason', async () => {
  const server = await fakeServer((msg, reply) => {
    if (msg.type === 'focus' && msg.pane === 't-nope') {
      reply({ id: msg.id, type: 'error', error: 'no such pane: t-nope' });
      return true;
    }
    if (msg.type === 'ask') {
      reply({ id: msg.id, type: 'error', error: 'no master agent in this space' });
      return true;
    }
    return false;
  });
  const client = new HeadlessClient({ socketPath: server.socketPath, reconnect: false });
  try {
    client.connect();
    await waitFor(() => client.state === 'connected' && client.snapshot);
    await assert.rejects(client.focus('t-nope'), /no such pane: t-nope/);
    await assert.rejects(client.ask('anyone there?'), /no master agent in this space/);
    // Connection survives command errors.
    const reply = await client.focus('t1');
    assert.strictEqual(reply.type, 'ok');
  } finally {
    client.dispose();
    await server.close();
  }
});

test('focus/space/handover events call onEvent and update client state', async () => {
  const server = await fakeServer((msg, reply, socket) => {
    if (msg.type === 'snapshot') {
      reply(Object.assign({ id: msg.id }, snapshotFixture([PANE])));
      setTimeout(() => {
        const send = (obj) => socket.write(JSON.stringify(obj) + '\n');
        send({ type: 'event', event: 'focus.changed', pane: 't7', space: 'local/dir:/tmp/other' });
        send({ type: 'event', event: 'space.changed', space: 'local/dir:/tmp/third' });
        send({
          type: 'event', event: 'handover.changed',
          handover: { pane: 't7', owner: 'vscode', since: 1700000001 },
        });
        send({ type: 'event', event: 'future.event', detail: 1 });
        send({ type: 'event', event: 'handover.changed', handover: null });
      }, 20);
      return true;
    }
    return false;
  });
  const events = [];
  const client = new HeadlessClient({
    socketPath: server.socketPath, reconnect: false,
    onEvent: (e) => events.push(e),
  });
  try {
    client.connect();
    await waitFor(() => events.length === 5);
    assert.deepStrictEqual(events.map((e) => e.event), [
      'focus.changed', 'space.changed', 'handover.changed',
      'future.event', 'handover.changed',
    ]);
    assert.strictEqual(client.focusedPane, 't7');
    assert.strictEqual(client.space, 'local/dir:/tmp/third');
    assert.strictEqual(client.handover, null);
    // Cached snapshot mirrored in place, so the tree re-renders
    // without a round trip.
    assert.strictEqual(client.snapshot.frontend.focus, 't7');
    assert.strictEqual(client.snapshot.frontend.space, 'local/dir:/tmp/third');
    assert.strictEqual(client.snapshot.handover, null);
    // No snapshot was re-requested for these events.
    assert.strictEqual(
      server.received.filter((m) => m.type === 'snapshot').length, 1);
  } finally {
    client.dispose();
    await server.close();
  }
});

test('sortPanesForPick puts agents first, blocked agents first of all', () => {
  const panes = [
    { address: 't1', label: 'shell', status: null, agent: null },
    { address: 't2', label: 'zeta-agent', status: 'idle', agent: { kind: 'claude' } },
    { address: 't3', label: 'alpha-agent', status: 'blocked', agent: { kind: 'codex' } },
    { address: 't4', label: 'beta-agent', status: 'working', agent: { kind: 'claude' } },
    { address: 't5', label: 'aaa-shell', status: null, agent: null },
  ];
  const sorted = sortPanesForPick(panes);
  assert.deepStrictEqual(sorted.map((p) => p.address), ['t3', 't4', 't2', 't5', 't1']);
  // Input untouched.
  assert.deepStrictEqual(panes.map((p) => p.address), ['t1', 't2', 't3', 't4', 't5']);
  assert.deepStrictEqual(sortPanesForPick(null), []);
});

test('buildSelectionPayload shape', () => {
  assert.deepStrictEqual(
    buildSelectionPayload('/tmp/proj/a.rs', 'let x = 1;', { start: 3, end: 5 }),
    {
      kind: 'selection',
      path: '/tmp/proj/a.rs',
      text: 'let x = 1;',
      range: { start: 3, end: 5 },
    });
});

test('buildModRows pinned first, modDescription badge/state/error', () => {
  const rows = buildModRows({ mods: [
    { name: 'zeta', label: 'Zeta', state: ['installed'], badge: null, commands: ['open'] },
    { name: 'clock', label: 'Clock', state: ['bundled', 'pinned'], badge: null, commands: ['open'] },
    { name: 'broken', label: 'Broken', state: ['installed'], badge: '!', error: 'mod.json: bad', commands: [] },
  ] });
  assert.deepStrictEqual(rows.map((m) => m.name), ['clock', 'broken', 'zeta']);
  assert.strictEqual(modDescription(rows[0]), 'bundled · pinned');
  assert.strictEqual(modDescription(rows[1]), '! · installed · mod.json: bad');
  // Project mods (refs #686): trust + dir on the row,
  // dir rides the verb so same-name projects stay apart.
  const proj = {
    name: 'wave', label: 'Wave', source: 'project',
    state: ['project', 'untrusted'], badge: '!',
    trust: 'untrusted', dir: '/tmp/proj', commands: [],
    error: 'project mod not trusted yet',
  };
  assert.strictEqual(modDescription(proj),
    '! · project · untrusted · /tmp/proj · project mod not trusted yet');
  assert.deepStrictEqual(modRef(proj),
    { mod: 'wave', dir: '/tmp/proj' });
  assert.deepStrictEqual(modRef('clock'), { mod: 'clock' });
  assert.deepStrictEqual(buildModRows(null), []);
  assert.deepStrictEqual(buildModRows({}), []);
  // Static verdict (refs #772): uni label on the row,
  // after trust/dir for project mods; no verdict field
  // (older backend) stays unlabelled, null universal is
  // the honest no-verdict dash.
  const verdicted = {
    name: 'wave', label: 'Wave', source: 'project',
    state: ['project', 'untrusted'], badge: '!',
    trust: 'untrusted', dir: '/tmp/proj', commands: [],
    verdict: {
      rtui: 'Compatible', webview: 'Partial',
      universal: 'Partial', scope: 'static',
      reasons: ['universal: herdr.username is rtui-only'],
    },
    error: 'project mod not trusted yet',
  };
  assert.strictEqual(modVerdictLabel(verdicted), 'uni:Partial');
  assert.strictEqual(modDescription(verdicted),
    '! · project · untrusted · /tmp/proj · uni:Partial · project mod not trusted yet');
  assert.strictEqual(modVerdictLabel({ name: 'x' }), null);
  assert.strictEqual(
    modVerdictLabel({ verdict: { universal: null } }), 'uni:—');
});

test('openMod sends exact mod verb shape, refreshes, errors verbatim', async () => {
  const server = await fakeServer();
  const client = new HeadlessClient({ socketPath: server.socketPath, reconnect: false });
  try {
    client.connect();
    await waitFor(() => client.state === 'connected' && client.snapshot);
    const mark = server.received.length;
    const reply = await client.openMod('example-badge');
    assert.strictEqual(reply.verb, 'mod');
    assert.strictEqual(reply.mod, 'example-badge');
    const sent = server.received.slice(mark).map((m) => {
      const copy = Object.assign({}, m); delete copy.id; return copy;
    });
    assert.deepStrictEqual(sent, [
      { type: 'mod', action: 'open', mod: 'example-badge' },
      { type: 'snapshot' },
    ]);
    await assert.rejects(client.openMod('nope'), /unknown mod nope/);
  } finally {
    client.dispose();
    await server.close();
  }
});

test('panel verbs exact shape, no refresh, errors verbatim', async () => {
  const server = await fakeServer();
  const client = new HeadlessClient({ socketPath: server.socketPath, reconnect: false });
  try {
    client.connect();
    await waitFor(() => client.state === 'connected' && client.snapshot);
    const mark = server.received.length;
    const reply = await client.modPanel('example-panel');
    assert.strictEqual(reply.panel.rows[0].text, 'count: 0');
    const acted = await client.modPanelAction('example-panel', 'inc');
    assert.strictEqual(acted.panel.rows[0].text, 'count: 1');
    assert.strictEqual(acted.badge, '1');
    await client.modPanelInput('example-panel', 'input-1', 'Shawn');
    const sent = server.received.slice(mark).map((m) => {
      const copy = Object.assign({}, m); delete copy.id; return copy;
    });
    assert.deepStrictEqual(sent, [
      { type: 'mod', action: 'panel', mod: 'example-panel' },
      { type: 'mod', action: 'panel-action', mod: 'example-panel', button: 'inc' },
      { type: 'mod', action: 'panel-input', mod: 'example-panel', input: 'input-1', value: 'Shawn' },
    ]);
    await assert.rejects(client.modPanel('nope'), /unknown mod nope/);
  } finally {
    client.dispose();
    await server.close();
  }
});

test('buildPanelHtml escapes mod text, CSP nonce, buttons', () => {
  const html = buildPanelHtml({
    title: '<script>alert(1)</script>',
    badge: '<b>1</b>',
    truncated: true,
    rows: [
      { kind: 'text', text: '<img src=x onerror=alert(1)>', bold: true },
      { kind: 'button', id: 'inc"onclick="x', label: '<Increment>', active: true },
      { kind: 'unsupported', node: 'input', text: 'field', note: 'slice B2' },
    ],
  }, 'NONCE123');
  assert.ok(!html.includes('<script>alert(1)</script>'));
  assert.ok(!html.includes('<img src=x'));
  assert.ok(html.includes('&lt;script&gt;'));
  assert.ok(html.includes('data-id="inc&quot;onclick=&quot;x"'));
  assert.ok(html.includes("script-src 'nonce-NONCE123'"));
  assert.ok(html.includes('default-src \'none\''));
  assert.ok(html.includes('panel truncated'));
  assert.strictEqual(escapeHtml('<a href="x">\''), '&lt;a href=&quot;x&quot;&gt;&#39;');
});

test('buildPanelHtml input/image/group rows, data-uri only', () => {
  const html = buildPanelHtml({
    title: 'Panel',
    rows: [
      { kind: 'group', label: '<cluster>', layout: 'row', rows: [
        { kind: 'input', id: 'input-1', value: 'a"b', placeholder: 'your <name>', multiline: false, rows: 1 },
        { kind: 'input', id: 'input-2', value: 'l1\nl2', multiline: true, rows: 3 },
        { kind: 'image', alt: 'dot', src: 'data:image/png;base64,iVBORw==' },
        { kind: 'image', alt: 'evil', src: 'https://example.com/x.png' },
        { kind: 'image', alt: 'evil2', src: 'data:text/html;base64,PHNjcmlwdD4=' },
      ] },
    ],
  }, 'NONCE123');
  assert.ok(html.includes('<section class="group row">'));
  assert.ok(html.includes('&lt;cluster&gt;'));
  assert.ok(html.includes('data-input="input-1"'));
  assert.ok(html.includes('value="a&quot;b"'));
  assert.ok(html.includes('placeholder="your &lt;name&gt;"'));
  assert.ok(html.includes('<textarea data-input="input-2" rows="3">'));
  assert.ok(html.includes('data-submit="input-1"'));
  assert.ok(html.includes('<img src="data:image/png;base64,iVBORw=="'));
  assert.ok(!html.includes('example.com'));
  assert.ok(!html.includes('data:text/html'));
  assert.ok(html.includes('img-src data:'));
  assert.ok(html.includes('panel-input'));
});

test('buildPanelHtml flowchart row painted SVG (refs #690)', () => {
  const html = buildPanelHtml({
    title: 'Panel',
    rows: [
      { kind: 'flowchart', text: 'flowchart: 2 nodes, 1 edges',
        nodes: [{ id: 'a', label: '<Start>' }, { id: 'b', label: 'End' }],
        edges: [{ from: 'a', to: 'b', label: 'go' }] },
    ],
  }, 'NONCE123');
  assert.ok(html.includes('<svg class="flowchart"'));
  assert.ok(html.includes('aria-label="flowchart: 2 nodes, 1 edges"'));
  assert.ok(html.includes('&lt;Start&gt;'));
  assert.ok(!html.includes('<Start>'));
});

test('buildPanelHtml pty snapshot row escaped pre (refs #686)', () => {
  const html = buildPanelHtml({
    title: 'Monitor',
    rows: [
      { kind: 'pty', terminal: 't1', title: null,
        lines: ['$ echo <hi>', 'hi & bye'],
        truncated_lines: true, scroll: 0,
        note: 'read-only snapshot \u2014 open the terminal to type' },
      { kind: 'pty', terminal: null, title: null, lines: [],
        truncated_lines: false, scroll: 0,
        note: 'no terminal selected' },
    ],
  }, 'NONCE123');
  assert.ok(html.includes('<pre class="pty">$ echo &lt;hi&gt;\nhi &amp; bye</pre>'));
  assert.ok(!html.includes('echo <hi>'));
  assert.ok(html.includes('pty: t1'));
  assert.ok(html.includes('earlier lines truncated'));
  assert.ok(html.includes('read-only snapshot'));
  assert.ok(html.includes('(no output yet)'));
  assert.ok(html.includes('no terminal selected'));
});

test('buildPanelHtml generated webview script parses (refs #673)', () => {
  const html = buildPanelHtml({
    title: 'Panel',
    rows: [
      { kind: 'button', id: 'panel_increment', label: 'Increment' },
      { kind: 'input', id: 'input-1', value: '', placeholder: 'name', multiline: false, rows: 1 },
    ],
  }, 'NONCE123');
  const m = html.match(/<script nonce="NONCE123">([\s\S]*?)<\/script>/);
  assert.ok(m, 'webview script present');
  // Parse only (never run): a SyntaxError here kills every
  // button/input handler in the real webview (shipped 0.4.0 bug:
  // \" inside a single-quoted string emitted a bare quote).
  assert.doesNotThrow(() => new Function(m[1]));
});

test('renderPanel skips identical ticker trees (refs #686)', () => {
  let sets = 0;
  const entry = { panel: { webview: {} } };
  Object.defineProperty(entry.panel.webview, 'html', {
    set() { sets += 1; },
  });
  const tree = { mod: 'clock', title: 'Clock', badge: null,
    rows: [{ kind: 'text', text: '12:00:00' }], truncated: false };
  assert.equal(renderPanel(entry, tree), true);
  assert.equal(renderPanel(entry, JSON.parse(JSON.stringify(tree))), false);
  assert.equal(sets, 1);
  tree.rows[0].text = '12:00:01';
  assert.equal(renderPanel(entry, tree), true);
  assert.equal(sets, 2);
});

test('buildPanelHtml canvas shapes inline SVG, XSS-safe (refs #686)', () => {
  const html = buildPanelHtml({
    title: 'Clock',
    rows: [{ kind: 'canvas', title: '<scene>', view_w: 160, view_h: 100,
      bg: '#0e131f', dropped: 1, shapes: [
        { type: 'line', x1: 80, y1: 50, x2: 80, y2: 8, fg: '#ff5555', width: 1.5 },
        { type: 'circle', cx: 80, cy: 50, r: 46, fg: 'red' },
        { type: 'path', fill: true, closed: true, fg: '#123456',
          subpaths: [[[30, 0], [40, 0], [40, 10], [30, 10]]] },
        { type: 'line', x1: 'x" onload="evil', y1: 0, x2: 1e9, y2: -5,
          fg: 'x" onload="evil' },
        { type: 'blob', fg: '#fff' },
      ] }],
  }, 'NONCE123');
  assert.ok(html.includes('<svg class="canvas" viewBox="0 0 160 100"'));
  assert.ok(html.includes('&lt;scene&gt;'));
  assert.ok(html.includes('stroke="#ff5555"'));
  assert.ok(html.includes('stroke="#ff0000"'));
  assert.ok(html.includes('<path d="M30 0L40 0L40 10L30 10Z" fill="#123456"'));
  assert.ok(!html.includes('onload'));
  assert.ok(!html.includes('blob'));
  assert.ok(html.includes('1 canvas shape(s) not on the panel wire'));
  // Over cap: honest note, no partial drawing.
  const big = buildPanelHtml({ title: 'GB', rows: [{
    kind: 'canvas', view_w: 160, view_h: 100,
    shapes: [{ type: 'points',
      points: Array.from({ length: 8193 }, () => [1, 1]) }],
  }] }, 'NONCE123');
  assert.ok(big.includes('canvas over the panel cap'));
  assert.ok(!big.includes('<svg'));
});

test('renderPanel panel.html: snapshot push, no rebuild (refs #770)', () => {
  const posted = [];
  let sets = 0;
  let html = '';
  const entry = { panel: { webview: {
    postMessage(m) { posted.push(m); },
  } } };
  Object.defineProperty(entry.panel.webview, 'html', {
    get() { return html; },
    set(v) { sets += 1; html = v; },
  });
  const tree = (n) => ({ mod: 'counter', title: 'Counter',
    badge: null, truncated: false, rows: [
      { kind: 'text', text: 'count: ' + n },
      { kind: 'button', id: 'inc', label: 'Increment' },
    ] });
  const ph = { html: '<p>panel</p><button>Increment</button>',
    label: 'panel.html + declarative fallback', hash: 'aaa' };
  assert.equal(renderPanel(entry, tree(0),
    { panelHtml: ph, panelHtmlRefusal: null }), true);
  assert.equal(sets, 1);
  assert.ok(html.includes('sandbox="allow-scripts"'));
  assert.ok(html.includes('panel.html + declarative fallback'));
  assert.equal(posted.length, 1);
  assert.equal(posted[0].type, 'snapshot');
  // Snapshot tick: push only, host html untouched.
  assert.equal(renderPanel(entry, tree(1)), true);
  assert.equal(sets, 1, 'no iframe rebuild on snapshot tick');
  assert.equal(posted.length, 2);
  assert.equal(posted[1].panel.rows[0].text, 'count: 1');
  // Identical snapshot: nothing.
  assert.equal(renderPanel(entry, tree(1)), false);
  assert.equal(posted.length, 2);
  // Hash change rebuilds; id-set change rebuilds.
  assert.equal(renderPanel(entry, tree(1),
    { panelHtml: { ...ph, hash: 'bbb' },
      panelHtmlRefusal: null }), true);
  assert.equal(sets, 2, 'rebuild on hash change');
  const tree2 = tree(1);
  tree2.rows.push({ kind: 'button', id: 'reset', label: 'Reset' });
  assert.equal(renderPanel(entry, tree2), true);
  assert.equal(sets, 3, 'rebuild on dispatchable-id change');
  assert.ok(html.includes('reset'));
});

test('renderPanel refused panel.html: declarative + named refusal (refs #770)', () => {
  const entry = { panel: { webview: { html: '',
    postMessage() {} } } };
  const tree = { mod: 'counter', title: 'Counter', badge: null,
    truncated: false, rows: [
      { kind: 'text', text: 'count: 0' },
      { kind: 'button', id: 'inc', label: 'Increment' },
    ] };
  // Backend refusal (missing/oversize/escape/invalid).
  assert.equal(renderPanel(entry, tree, {
    panelHtml: null,
    panelHtmlRefusal:
      'panel.html refused: missing (panel.html not found in the mod dir)',
  }), true);
  assert.ok(entry.panel.webview.html.includes('count: 0'),
    'declarative fallback renders, never blank');
  assert.ok(entry.panel.webview.html.includes('refused: missing'));
  // Host validation refusal (remote code) also falls back.
  assert.equal(renderPanel(entry, tree, {
    panelHtml: { html: '<script src="https://x.invalid/a.js"></script>',
      label: 'Partial (webview-only, no declarative fallback)',
      hash: 'ccc' },
    panelHtmlRefusal: null,
  }), true);
  assert.ok(entry.panel.webview.html.includes('count: 0'));
  assert.ok(entry.panel.webview.html
    .includes('panel.html refused: external script src'));
  // Partial label shown when panel.html serves without fallback.
  assert.equal(renderPanel(entry, tree, {
    panelHtml: { html: '<p>only</p>',
      label: 'Partial (webview-only, no declarative fallback)',
      hash: 'ddd' },
    panelHtmlRefusal: null,
  }), true);
  assert.ok(entry.panel.webview.html
    .includes('Partial (webview-only, no declarative fallback)'));
});
