# herdr-rtui for Android — the layer

Android UI is just a layer; it calls the same herdr-rtui. One binary,
one config, one set of mods, one name. This app owns the phone-shaped
frame — touch, keyboard, tabs, theme, notifications — and herdr-rtui
owns hc, spaces, status, panes and mods. No second client logic in
Kotlin to drift.

Small is the target. No package system: a fixed bundle updated by APK,
plus binaries the user drops into `~/bin` themselves.

## Slice 3: app runs herdr-rtui on launch

- The default/front-door tab is **herdr-rtui** itself: on launch the
  app auto-starts local hc (slice 2), then a herdr-rtui session
  (bundled `libherdr-rtui.so`, same env as the shell — `HC_BIN` /
  `HC_SOCKET`, HOME config/mods) runs in the terminal surface, live
  against the local core. Extra keys, sticky Ctrl/Alt, the Ctrl-B
  panel and the composer work with that session; **Shell** stays a
  tab/session, **Inbox** stays a clearly labelled placeholder.
- Honest failure: if rtui is not bundled or exits, the session
  prints the reason (plus `~/hc-status.txt`) and falls back to an
  interactive shell in the same session — never a silent demo or a
  placeholder presented as live. Type `herdr-rtui` to retry.
- Android layout profile (managed, marker-guarded
  `~/.config/herdr-rtui/settings.json`, user edit wins): portrait
  single-pane full-width, sidebar starts hidden as a drawer
  (`prefix+b` / ◀ toggles spaces/machines), `click_bar: compact`,
  `space_fold: accordion`. Bottom nav Inbox / herdr-rtui / Shell,
  status chip + composer + extra keys around the surface. Same
  binary/config/mods — no second Kotlin hc client; the layer only
  sends chords/clicks/composer lines to the rtui PTY. Responsive
  `layout_profile: auto|android|desktop` inside rtui (landscape
  split returns automatically) is a filed follow-up.
- UNVERIFIED until a device pass: rtui render/input on the phone,
  hc live chip, background behaviour, touch targets/swipe.

## Slice 2: local hc bundled, rtui connects live (#309)

- `hc` (herdr-core) ships in the APK as `libhc.so`: our fork-built
  linux-aarch64 **statically linked** binary (jshawnwang/herdr-core
  rolling `dev` prerelease, fork commit `15ab0ff`, binary reports
  upstream base `hc 0.1.23`; tarball + binary sha256 pinned and
  verified in CI by `scripts/fetch-hc.sh`, ELF gate: aarch64, no
  interpreter, no dynamic deps). The fork binary is larger than
  the official 0.1.23 one (20.6 MB vs 7.3 MB; upstream master grew
  since the release), so the APK grows with it. No hardcoded app paths —
  HOME / `XDG_*` / `HC_SOCKET` env points it at app-private storage,
  so the same file also runs in Termux (below).
- On launch the app auto-starts the local core with a BusyBox ash
  shell terminal (`hc server start`, then `hc run --bg --name shell`
  only if no terminal is live). `hc` / `herdr-core` are on PATH in
  the shell; `$HC_BIN` + `$HC_SOCKET` are set, so `herdr-rtui`
  connects live to the local core instead of demo. A managed
  `~/.config/herdr-core/config.toml` points hc's shell at BusyBox
  ash (remove its marker line to own the file).
- Failure is visible, never a silent demo: the status chip shows
  `hc: live …` or `hc: FAILED …` with the reason, and the same line
  is written to `~/hc-status.txt` and printed by the shell profile.
- CI also uploads a standalone `herdr-rtui-hc-android` artifact:
  the same binary as plain `hc`, plus `hc.sha256`, `LICENSE`,
  `THIRD-PARTY-NOTICES`, `VERSION.txt`.

### Termux test (same binary, no APK)

Download the `herdr-rtui-hc-android` artifact from the android
workflow run, unzip it, then in Termux:

```sh
cp hc "$PREFIX/bin/hc"
chmod +x "$PREFIX/bin/hc"
hc --version                 # expect: hc 0.1.23
hc run --bg --name shell "$SHELL"
hc ls                        # expect a live "shell" terminal
herdr-rtui --check           # expect live hc, not demo
```

Verify the download first: `sha256sum -c hc.sha256` next to the
binary. In Termux, hc keeps its socket under `$PREFIX/tmp` (rtui's
socket search already tries there); no env setup needed.

## Slice 1: UI + BusyBox shell spike

- Bottom tabs: Inbox / herdr-rtui / Shell (slice 1 had Inbox / Pane /
  Shell placeholders with Shell as front door; slice 3 makes
  herdr-rtui the front door).
- Shell tab: BusyBox `ash` in a PTY (Termux terminal libraries),
  multiple sessions, extra-keys rows, always-visible toolbar with
  sticky/lock Ctrl and Alt (tap arms, double-tap locks), a Ctrl-B
  shortcut panel with labelled buttons, and a composer line with a
  raw-typing toggle. Pinch changes font size.
- Built-in BusyBox provides basic utilities only (trimmed applet set,
  see `busybox/config-fragment`): `ls cp mv rm grep sed awk vi tar
  gzip unzip wget ping ps kill find xargs sha256sum diff patch …`.
  Applet names dispatch by symlink to the bundled binary.
- `herdr-rtui` is callable from the shell when CI bundled the Android
  build (`libherdr-rtui.so`); that build now includes QuickJS
  (default features + `bindgen` for aarch64-linux-android), so JS
  mods run in-app — see `docs/android-js-mods.md`. The Termux
  prebuilt keeps its honest JSON-only label. If a build has no
  bundled binary, the shell says so plainly instead of faking it.
- HOME is app-private files; config and mods are plain files there.
  `~/bin` is first on PATH, ready for user binaries.

## Roadmap

1. ~~**Pane**: same herdr-rtui full-screen in the terminal surface~~
   — done in slice 3 as the herdr-rtui front-door tab.
2. **Inbox**: needs-you cards (approvals, blocked, done) rendered by
   the layer from a machine-readable herdr-rtui state mode; tapping a
   card lands in that pane.
3. **User binaries instead of a package system**: import or download
   an aarch64 Android binary into `~/bin` and run it from the shell —
   a newer herdr-rtui dev build, `ssh`, whatever the user brings
   (`hc` itself is bundled since slice 2). Import shows
   name/size/sha256 and never auto-runs.
4. **Codemode system UI**: codemode events dynamically using
   system-level Android UI — a script calls `tools.ui.*` with a small
   declarative schema (ask/confirm/choice/input/file/biometric/
   notify/share), this layer renders it natively (sheet, notification
   actions, picker), and the human answer resumes the script as a
   structured value. Same script, dynamic UI per device. Capability
   allowlist and per-capability consent are part of that slice.

## Build

CI builds a release APK (`.github/workflows/android.yml`): BusyBox from
pinned upstream source, the pinned static hc binary
(`scripts/fetch-hc.sh`), herdr-rtui for `aarch64-linux-android`, then
Gradle `assembleRelease` (debuggable=false; see Release APK below
for signing). The APK and the standalone hc binary are uploaded as
workflow artifacts; sideload it to try.

Locally you need JDK 17, Gradle 8.9, the Android SDK/NDK, and Rust
with the `aarch64-linux-android` target:

```sh
sh android/scripts/build-busybox.sh
sh android/scripts/fetch-hc.sh
gradle -p android assembleDebug
```

## Licences

- herdr-rtui and this layer: see the repository `LICENSE`.
- Terminal emulator/view: Termux libraries
  (`com.termux.termux-app:terminal-view:0.118.0` from JitPack, with
  `terminal-emulator` as its dependency), Apache-2.0. The GPL Termux
  app code and `termux-shared` are not used.
- BusyBox: GPL-2.0-only, shipped as a separate binary
  (`libbusybox.so`), never linked into herdr-rtui. Corresponding
  source: upstream BusyBox 1.36.1 tarball
  (sha256 `b8cc24c9574d809e7279c3be349795c5d5ceb6fdf19ca709f80cde50e47de314`)
  plus `android/busybox/config-fragment` and
  `android/scripts/build-busybox.sh` in this repository — that script
  is the complete build recipe.
- herdr-core (`hc`): Apache-2.0, shipped unmodified as a separate
  binary (`libhc.so`), never linked into herdr-rtui. Pinned
  fork-built linux-aarch64 tarball from jshawnwang/herdr-core
  immutable `dev-b4f5f94ba740` prerelease at fork commit
  `b4f5f94ba740ffd35bf935d871f369b70bfb60fc` (base `hc 0.1.23`,
  tarball sha256
  `7a5fae9ffc2b495b9ea1d7f49c05bc82c79eb19658adbf315ae506e50f24b8bd`,
  binary sha256
  `3b5e81961d3db7373afc00f65132530467ebe11ba85709a2cbcf66e7200bfbae`)
  fetched by `android/scripts/fetch-hc.sh`; its `LICENSE` +
  `THIRD-PARTY-NOTICES` ship in the APK assets under `herdr-core/`
  and in the standalone artifact.

## UNVERIFIED

- Everything on a real device: BusyBox ash session, applet symlink
  exec from app data, `herdr-rtui` launch, phone-width layout,
  soft-keyboard behaviour, background-process limits.
- `hc` running locally on Android (slice 2 bundles it; CI proves
  the APK contents and the ELF shape, not device exec): static
  binary exec from `nativeLibraryDir`, Unix socket in app-private
  storage, PTY shell terminal under hc, core surviving in the
  background, and the same binary in Termux. Device verification
  is the human step after the slice-2 PR.
- JS mods in-app on a real device (QuickJS build in CI; render/input UNVERIFIED).
- https in BusyBox `wget` with the trimmed config.

## Release APK (not debug)

CI builds `assembleRelease` (debuggable=false) and uploads
`herdr-rtui-android-release-apk` containing
`herdr-rtui-android-release.apk` + `.sha256`, verified in CI with
apksigner + aapt (signed, not debuggable). Signing: owner release
keystore from CI secrets (`ANDROID_KEYSTORE_BASE64`,
`ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`,
`ANDROID_KEY_PASSWORD`) when configured; until then the release
build is debug-key-signed and sideload-only — not a store/formal
release. Generate a keystore locally, never commit it:

```sh
keytool -genkeypair -v -keystore release.keystore -alias herdr-rtui \
  -keyalg RSA -keysize 2048 -validity 10000
base64 -w0 release.keystore  # value for ANDROID_KEYSTORE_BASE64 secret
```

Note: switching signing keys means uninstalling the old APK first
(Android refuses in-place upgrade across keys).
