# herdr-rtui (npm)

Ratatui terminal client for **herdr-core (`hc`)** — character cells
only, no GPU, works over SSH, with JS mods. This npm package
downloads the matching prebuilt binary from GitHub Releases at
install time (SHA-256 verified against the release's
`SHA256SUMS.txt`) and exposes it as a command.

Real terminals need **herdr-core (`hc`)** — herdr-rtui is a
frontend of herdr-core. On Linux/macOS this package bundles a
pinned, unmodified [herdr-core](https://herdr.dev/) (Apache-2.0; LICENSE +
THIRD-PARTY-NOTICES in licenses/herdr-core/) beside herdr-rtui,
so just run herdr-rtui with no flags — it auto-launches `hc` +
a shell. A user-installed `hc`/`herdr-core` on `PATH` still
wins. `--demo` forces fake demo data (preview only).

```sh
npm install -g herdr-rtui
herdr-rtui
# preview only, no hc needed:
npx herdr-rtui --demo
```

Also included: `convert-mod`, the herdr-app mod converter with a
supported / approximated / not-supported report.

Supported via npm: Linux x86_64 (glibc; for musl/Alpine/old glibc
install with `HERDR_RTUI_TARGET=x86_64-unknown-linux-musl`),
macOS Apple Silicon + Intel, Windows x86_64. Termux/Android is not
supported via npm — use the release archive or
`scripts/install-termux.sh` from the repo.

Docs, mods gallery, and source:
https://github.com/jshawnwang/herdr-rtui
