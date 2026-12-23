'use strict';

// herdr-rtui VS Code extension, read-only sidebar slice (refs #620).
//
// Plain JavaScript, zero runtime dependencies, no build step. It talks
// to `herdr-rtui --headless` over its owner-only Unix socket using the
// JSON-lines protocol v1 (hello / snapshot / snapshot.invalidated /
// notify). The protocol has no commands yet, so this frontend cannot
// focus, send, or hand over — clicking a pane only shows what is known
// about it, and the TUI command is the escape hatch.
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

/**
 * JSON-lines client for the headless protocol.
 *
 * Options: socketPath, onSnapshot(snapshot), onNotify(event),
 * onState(state, detail), onError(err), reconnect (default true),
 * reconnectMinMs / reconnectMaxMs backoff bounds, debounceMs for
 * coalescing snapshot.invalidated bursts.
 */
class HeadlessClient {
  constructor(options) {
    const opts = options || {};
    if (!opts.socketPath) throw new Error('HeadlessClient: socketPath required');
    this.socketPath = opts.socketPath;
    this.onSnapshot = opts.onSnapshot || (() => {});
    this.onNotify = opts.onNotify || (() => {});
    this.onState = opts.onState || (() => {});
    this.onError = opts.onError || (() => {});
    this.reconnectEnabled = opts.reconnect !== false;
    this.reconnectMinMs = opts.reconnectMinMs || 500;
    this.reconnectMaxMs = opts.reconnectMaxMs || 10000;
    this.debounceMs = opts.debounceMs == null ? 150 : opts.debounceMs;

    this.state = 'disconnected'; // disconnected | connecting | connected
    this.hello = null;
    this.snapshot = null;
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
        capabilities: ['snapshot', 'events', 'notify'],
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
      }
      // Unknown events are ignored, like unknown fields.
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
    try { this.onSnapshot(snap); } catch (_) { /* listener bug */ }
    return snap;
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
    const blocked = root.panes.filter((p) => p.status === 'blocked').length;
    const parts = [];
    if (space.machine) parts.push(space.machine);
    parts.push(root.panes.length + (root.panes.length === 1 ? ' pane' : ' panes'));
    if (blocked) parts.push(blocked + ' blocked');
    const item = new vscode.TreeItem(
      space.label || space.id, vscode.TreeItemCollapsibleState.Expanded);
    item.description = parts.join(' · ');
    item.iconPath = new vscode.ThemeIcon(blocked ? 'warning' : 'folder');
    item.tooltip = [space.id, space.dir].filter(Boolean).join('\n');
    item.contextValue = 'herdrSpace';
    return { item, children: root.panes.map((p) => this._paneNode(p)) };
  }

  _paneNode(pane) {
    const item = new vscode.TreeItem(
      (pane.label || pane.address) + '  ' + pane.address,
      vscode.TreeItemCollapsibleState.None);
    const parts = [];
    if (pane.status) parts.push(pane.status);
    if (pane.agent && pane.agent.kind) parts.push(pane.agent.kind);
    if (pane.agent && pane.agent.reach) parts.push('reach: ' + pane.agent.reach);
    item.description = parts.join(' · ');
    item.iconPath = new vscode.ThemeIcon(statusIconName(pane.status));
    item.tooltip = [pane.cwd, pane.machine, pane.space].filter(Boolean).join('\n');
    item.contextValue = 'herdrPane';
    item.command = {
      command: 'herdr-rtui.showPane',
      title: 'Show Pane',
      arguments: [pane],
    };
    return { item, children: [] };
  }
}

function updateStatusBar() {
  if (!statusBarItem || !treeProvider) return;
  const snap = treeProvider.snapshot;
  if (treeProvider.state === 'connected' && snap && snap.live) {
    const blocked = blockedCount(snap);
    const panes = (snap.panes || []).length;
    statusBarItem.text = '$(terminal) herdr-rtui: ' + panes + ' pane' + (panes === 1 ? '' : 's')
      + (blocked ? '  $(warning) ' + blocked + ' blocked' : '');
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
      updateStatusBar();
    },
    onNotify: (event) => {
      const label = event.label || event.pane || 'pane';
      vscode.window.showWarningMessage(
        'herdr-rtui: pane blocked: ' + label + ' (' + (event.pane || '?') + ')');
    },
    onState: (state, detail) => {
      treeProvider.state = state;
      treeProvider.lastError = detail || null;
      treeProvider.refresh();
      updateStatusBar();
    },
    onError: () => { /* state + tree carry the honest status */ },
  });
  activeClient.connect();
  return activeClient;
}

function activate(context) {
  if (!vscode) return;
  treeProvider = new SpacesTreeProvider();
  treeProvider.socketPath = socketPathFor(config());
  context.subscriptions.push(
    vscode.window.registerTreeDataProvider('herdr-rtui.spaces', treeProvider));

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
    vscode.commands.registerCommand('herdr-rtui.showPane', (pane) => {
      if (!pane) return;
      const bits = [pane.label, pane.address, pane.status, pane.cwd]
        .filter(Boolean).join(' · ');
      vscode.window.showInformationMessage(
        'herdr-rtui pane: ' + bits
        + ' — read-only sidebar; the protocol has no focus/send command yet, '
        + 'use Open TUI to interact.');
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
  blockedCount,
  activate,
  deactivate,
};
