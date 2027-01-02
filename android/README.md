# herdr-rtui for Android — the layer

Android UI is just a layer; it calls the same herdr-rtui. One binary,
one config, one set of mods, one name. This app owns the phone-shaped
frame — touch, keyboard, tabs, theme, notifications — and herdr-rtui
owns hc, spaces, status, panes and mods. No second client logic in
Kotlin to drift.

Small is the target. No package system: a fixed bundle updated by APK,
plus binaries the user drops into `~/bin` themselves.


## Needs-you face (#854)

Bottom nav **Needs you / Spaces / Pane / Shell**. Needs you is
home: declared approve/decline/choose cards from the desktop
brain (big touch targets, stable order), ask with the phone
IME, status/step strip with the current phase explicit,
desktop switch acting on the brain machine, detail on the web
page. Spaces lists brain spaces and keeps the local-hc
Tailscale peer connect (#817). Pane is the same herdr-rtui
binary against local hc; Shell is BusyBox ash. No second
Kotlin hc client: Kotlin renders the brain snapshot and sends
declared actions only.

Brain endpoint (desktop, opt-in): settings.json
`"web": {"tailnet": {"bind": "100.x.y.z", "allow": ["login-or-node"]}}`
— `bind` is the brain's own Tailscale 100.64.0.0/10 address,
`allow` lists WhoIs login/node names. The daemon binds only
that CGNAT address beside loopback, WhoIs-checks each peer,
requires the persisted web token, and serves face routes only
— exactly: dashboard page + websocket, snapshot metadata
(spaces/cards/agents/desktop state), declared card actions,
desktop start/stop, space ask, agent detail. Config writes,
static files, reports, published HTML and space pages stay
loopback-only, refused by name on this face. Never
LAN/public/Funnel. Prefer full WhoIs login names or node
FQDNs in `allow` (short node labels also match, easier to
confuse). WhoIs uses tailscaled's Linux LocalAPI socket
(`/var/run/tailscale/tailscaled.sock`); a brain without it
(non-Linux, socket elsewhere) refuses every tailnet peer by
name, loopback unaffected. In the app, enter the brain
address + web token (desktop TUI menu link); both stay in
app-private preferences — the token is plaintext inside the
app sandbox, not encrypted storage. Detail opens the
dashboard with the token in the URL fragment, which can
linger in browser history; rotate the token in the desktop
TUI to invalidate a leaked copy, then re-enter it here. QuickJS and `desktop.*` run
brain-side; `desktop.*` on the phone is named unavailable.
Brain offline clears actionable cards — approve/ask/switch
unavailable by name, never faked; reconnect resumes from a
fresh snapshot. Flowchart/canvas reduce to the step strip +
detail link; PTY stays in Pane.

UNVERIFIED: real phone/tailnet approve round-trip, ask IME,
desktop switch, detail link, touch targets.

## Terminal surface: Ghostty terminal part (#575)

The terminal surface is the **terminal part only** of our staging fork
[jshawnwang/termux-app-ghostty](https://github.com/jshawnwang/termux-app-ghostty):
`terminal-emulator` (libghostty-vt + Vulkan renderer, Kitty
graphics/keyboard) + `terminal-view`, vendored as pinned AARs in
`app/libs/`. The Termux app, bootstrap/userland, `pkg`/`apt`, plugins
and `com.termux` identity are **not** taken; this app keeps its own
identity, bundled hc/rtui/BusyBox, extra keys and composer. Floor:
Android 10+ (minSdk 29) and Vulkan 1.1 — without Vulkan the terminal
stays blank, that is a known device floor, not a silent fallback.

Pin (never advances silently; bump = deliberate change with new
hashes here + in `scripts/verify-terminal-aars.sh`, device gates
re-run):

- Fork commit `787b2498c78b6b4d3ea53a4989b856ec0db28284`
  (branch `ghostty`), Ghostty pin
  `ee1ceb20da187f9bbc3e018bd405dd948b2be7e5` (libghostty-vt
  1.0.3-dev) inside it.
- `terminal-emulator-ghostty-787b2498.aar` — release variant,
  2,229,514 bytes,
  sha256 `b22a324096e57e06d4de4b57a503170ab862126704a69d1e5479907291032f27`,
  contains only `jni/arm64-v8a/libtermux.so`.
- `terminal-view-ghostty-787b2498.aar` — release variant,
  54,154 bytes,
  sha256 `c27cff3ea5d6dc0cb02b66d43bac7b759c1f35c60961d0ec0f61adf0af322d6a`,
  no native libs.
- Rebuild from the fork clone:
  `TERMUX_ABIS=arm64-v8a ./gradlew :terminal-emulator:assembleRelease :terminal-view:assembleRelease`
  (release variant only — debug AARs are never vendored),
  copy the AARs into `app/libs/` under the pinned names, update the
  hashes, run `sh android/scripts/verify-terminal-aars.sh`.
- Licences: the two libraries are Apache-2.0 (the Termux exception
  libraries); Ghostty/libghostty-vt is MIT. The GPL Termux app code
  and `termux-shared` are not used.
- OSC clipboard is write-only: programs may set text (current
  session only) but reads are denied until a consent flow exists;
  user-initiated paste is unaffected. Desktop-notification
  permission is requested on demand at the first notification,
  never at launch.
- UNVERIFIED until a device pass: Kitty graphics painting, Kitty
  keyboard (`CSI ? u`, Shift+Enter), zh-TW IME composition, Vulkan
  behaviour, accessibility (#561).

## Slice 3: app runs herdr-rtui on launch

- Pane is **herdr-rtui** itself: on launch the
  app auto-starts local hc (slice 2), then a herdr-rtui session
  (bundled `libherdr-rtui.so`, same env as the shell — `HC_BIN` /
  `HC_SOCKET`, HOME config/mods) runs in the terminal surface, live
  against the local core. Extra keys, sticky Ctrl/Alt, the Ctrl-B
  panel and the composer work with that session; **Shell** stays a
  tab/session; Needs you is home (#854).
- Honest failure: if rtui is not bundled or exits, the session
  prints the reason (plus `~/hc-status.txt`) and falls back to an
  interactive shell in the same session — never a silent demo or a
  placeholder presented as live. Type `herdr-rtui` to retry.
- Android layout profile (managed, marker-guarded
  `~/.config/herdr-rtui/settings.json`, user edit wins): portrait
  single-pane full-width, sidebar starts hidden as a drawer
  (`prefix+b` / ◀ toggles spaces/machines), `click_bar: compact`,
  `space_fold: accordion`. Bottom nav Needs you / Spaces / Pane / Shell (#854),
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
- Shell tab: BusyBox `ash` in a PTY (Ghostty terminal part, #575;
  slice 1 used the Termux terminal libraries),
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

Locally you need JDK 17, Gradle 8.9, the Android SDK/NDK, Rust
with the `aarch64-linux-android` target
(`rustup target add aarch64-linux-android`), and libclang for
bindgen (`libclang-dev`, or the NDK's own libclang is picked up).
One script stages the same bundled front door CI stages
(BusyBox + pinned hc + herdr-rtui, refs #600 slice 1) and verifies
it before Gradle runs:

```sh
sh android/scripts/build-bundle.sh   # busybox + hc + rtui + verify
gradle -p android assembleDebug      # or assembleRelease
```

Skipping the bundle still builds, but the APK honestly reports
not-bundled on launch and falls back to a shell — that is a
surface-only build, not the front door. `build-bundle.sh` is
`build-busybox.sh` + `fetch-hc.sh` + `build-rtui.sh` (the cargo
step CI used to inline; CI now runs the same script) +
`verify-bundle.sh` (jniLibs aarch64 ELF + size/sha256 report,
fails naming the missing piece) + `verify-terminal-aars.sh`.
Staged binaries live in gitignored `jniLibs/arm64-v8a/` and are
never committed.

## Licences

- herdr-rtui and this layer: see the repository `LICENSE`.
- Terminal emulator/view: Ghostty terminal part, vendored pinned
  AARs from jshawnwang/termux-app-ghostty@787b2498 (see above),
  Apache-2.0 libraries, Ghostty/libghostty-vt MIT. The GPL Termux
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
  immutable `dev-2c85df82fdd1` prerelease at fork commit
  `2c85df82fdd1f14863383ad11fca5f3a5f7dd2ca` (base `hc 0.1.23`,
  tarball sha256
  `957714cd31a3a17ee0a18eb2cce3af03fcef1c49de49cf6c4b75be7cf42594c4`,
  binary sha256
  `97976fa5a207827f8a456f398863d808bf406700c25857c9f6c3e0b9637412a2`)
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
