# 0001 — same-realm VmLauncher (local-only)

Why: upstream pi-codemode launches scripts in a
QuickJS-WASM VM (worker/inline/remote transport, the only
dependency `quickjs-wasi`). The herdr-rtui / herdr-app mod
realm already is QuickJS, so the VM transport is dropped
and `mods/herdr-cm/lib/launcher.js` implements the
`VmLauncher` seam (`(data, events) => {post, stop}`) by
evaluating the vendored prelude in-realm:

- prelude globals are installed on a fresh object bound as
  `globalThis`, then passed to the compiled script as
  parameters — the real mod realm globals (e.g. `console`)
  are untouched and repeat runs work;
- bridge messages are delivered on microtasks so host
  handling never re-enters the script stack;
- the first script segment is deferred to a microtask so
  the channel exists first and a host interrupt settles via
  the caller's timeout hook (#216);
- syntax errors settle as script errors (`done ok:false`),
  mirroring upstream `vm.js`;
- deterministic replay (`start()`) is rejected explicitly:
  same-realm cannot control clock/random/WeakRef;
- `stalled()` is not polled: same-realm scripts may await
  host timers (`sleep`) with no pending tool call, which
  upstream's no-timers VM soundness does not cover;
  deadline/budget/cancel cover hangs instead;
- `performance`/`AbortController` shims are installed only
  when the realm lacks them.

No diff to vendored files. Local-only: upstream has no
same-realm host to offer this to; if a host later exposes a
fresh QuickJS context with interrupt + memory limits, only
this launcher changes and the same vendored files gain real
isolation.

Honest limit: same-realm eval is API restriction, not a
sandbox. Caps at the bridge (tools/store/output) hold; CPU
is bounded per synchronous segment by the host interrupt;
`stop()` is cooperative.
