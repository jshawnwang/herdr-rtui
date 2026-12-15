# herdr-rtui for Android — the layer

Android UI is just a layer; it calls the same herdr-rtui. One binary,
one config, one set of mods, one name. This app owns the phone-shaped
frame — touch, keyboard, tabs, theme, notifications — and herdr-rtui
owns hc, spaces, status, panes and mods. No second client logic in
Kotlin to drift.

Small is the target. No package system: a fixed bundle updated by APK,
plus binaries the user drops into `~/bin` themselves.

## Slice 1 (this code): UI + BusyBox shell spike

- Bottom tabs: Inbox / Pane / Shell. Inbox and Pane are honest
  placeholders in slice 1; Shell is real and is the front door for now.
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
  build (`libherdr-rtui.so`); that build is the JSON-mods
  (`--no-default-features`) variant, same honest label as the Termux
  prebuilt, until the QuickJS Android build is green. If a build has
  no bundled binary, the shell says so plainly instead of faking it.
- HOME is app-private files; config and mods are plain files there.
  `~/bin` is first on PATH, ready for user binaries.

## Roadmap

1. **Pane**: same herdr-rtui full-screen in the terminal surface,
   gestures and shortcut panel sending the chords rtui already knows.
2. **Inbox**: needs-you cards (approvals, blocked, done) rendered by
   the layer from a machine-readable herdr-rtui state mode; tapping a
   card lands in that pane.
3. **User binaries instead of a package system**: import or download
   an aarch64 Android binary into `~/bin` and run it from the shell —
   a newer herdr-rtui dev build, `hc`, `ssh`, whatever the user
   brings. Import shows name/size/sha256 and never auto-runs.
4. **Codemode system UI**: codemode events dynamically using
   system-level Android UI — a script calls `tools.ui.*` with a small
   declarative schema (ask/confirm/choice/input/file/biometric/
   notify/share), this layer renders it natively (sheet, notification
   actions, picker), and the human answer resumes the script as a
   structured value. Same script, dynamic UI per device. Capability
   allowlist and per-capability consent are part of that slice.

## Build

CI builds a debug APK (`.github/workflows/android.yml`): BusyBox from
pinned upstream source, herdr-rtui for `aarch64-linux-android`, then
Gradle `assembleDebug`. The APK is uploaded as a workflow artifact;
there is no release publishing and no signing secret — debug signing
only, sideload it to try.

Locally you need JDK 17, Gradle 8.9, the Android SDK/NDK, and Rust
with the `aarch64-linux-android` target:

```sh
sh android/scripts/build-busybox.sh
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

## UNVERIFIED in slice 1

- APK build itself until the android workflow runs green in CI
  (no Android SDK on the authoring machine).
- Everything on a real device: BusyBox ash session, applet symlink
  exec from app data, `herdr-rtui` launch, phone-width layout,
  soft-keyboard behaviour, background-process limits.
- `hc` running locally on Android; slice 1 does not bundle it.
- QuickJS/JS mods in-app (JSON mods only, as labelled above).
- https in BusyBox `wget` with the trimmed config.
