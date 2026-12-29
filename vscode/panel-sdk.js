// panel.html SDK (refs #692 slice 5): the only bridge an
// author panel.html gets. Injected by the host into the
// sandboxed iframe; the panel never sees a token, socket,
// or host object. Actions are gesture-bound by construction:
// the host forwards only ids the mod's declarative tree
// declares dispatchable, through the existing panel-action /
// panel-input verbs. View-only: snapshots arrive via
// onSnapshot, the panel cannot call host APIs directly.
(function (root) {
  'use strict';
  let snapshotCb = null;
  let lastSnapshot = null;
  function post(msg) {
    root.parent.postMessage(
      Object.assign({ herdrPanel: 1 }, msg), '*');
  }
  root.addEventListener('message', (event) => {
    const msg = event.data;
    if (!msg || msg.herdrPanel !== 1) return;
    if (msg.type === 'snapshot') {
      // Cache: a snapshot can arrive before the author
      // script registers onSnapshot (host pushes on open).
      lastSnapshot = msg.panel;
      if (snapshotCb) snapshotCb(msg.panel);
    }
  });
  root.herdrPanel = {
    /** Click a declared button id (gesture handler only). */
    action(id) {
      post({ type: 'panel-action', id: String(id) });
    },
    /** Submit a declared input id + value. */
    input(id, value) {
      post({ type: 'panel-input', id: String(id),
        value: String(value == null ? '' : value) });
    },
    /** Receive declarative panel snapshots (view state). */
    onSnapshot(cb) {
      snapshotCb = cb;
      if (lastSnapshot) cb(lastSnapshot);
    },
  };
})(typeof self !== 'undefined' ? self : this);
