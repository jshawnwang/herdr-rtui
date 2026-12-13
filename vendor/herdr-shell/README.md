# herdr-shell

Herdr's QuickJS mod runtime and GPUI bridge.

## Provenance and maintenance

This crate originated from upstream [`gpui-kit`](https://github.com/longbridge/gpui-kit)
`crates/shell` at commit `1ccf011`, plus Herdr's changes.

From this point on, `herdr-shell` is Herdr's own code rather than a vendored copy kept in
sync with upstream. Upstream improvements are ported by behavior rather than merged.

## License

Licensed under the Apache License, Version 2.0. See [`LICENSE-APACHE`](LICENSE-APACHE)
beside this crate and `THIRD-PARTY-NOTICES` at the repository root.

## hr vendoring (refs #193)

This copy is vendored into herdr-rtui from herdr-app
`crates/herdr-shell` at the pin in `UPSTREAM.toml`, with the local
patch stack in `patches/herdr-shell/`. hr builds it headless:
GPUI/JIT features off; leaf + semantic spec/snapshot + headless
QuickJS runtime seam compile, GPUI-coupled engine/materialize/
typings cfg'd out (source kept for sync, not compiled/linked). Daily upstream sync canary:
`.github/workflows/upstream-sync.yml`. Do not edit this tree
without updating the patch stack.
