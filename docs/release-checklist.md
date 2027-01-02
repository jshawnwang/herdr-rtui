# Release checklist

## Dev vs full (issue #94)

- Dev: every push to `main` (merged PR) auto-builds the
  x86_64 glibc desktop dev default (AlmaLinux 8 container,
  GLIBC ≤2.28 verified in the build leg, desktop feature
  built in, HUD auto-on / `--no-desktop` opt-out; refs
  #839) + aarch64 musl (try page; Android stays musl-based,
  desktop feature off, no dev APK) + Windows, stamped
  `<next-patch>-pr<PR>-<MMDDHHMM>` (e.g. last release
  `0.2.9` in `Cargo.toml` -> `0.2.10-pr111-12122229`; semver
  prerelease of the next patch, so it sorts after `0.2.9`
  and before `0.2.10` — `0.2.9-pr...` would sort before the
  released `0.2.9`. Ordering: `0.2.10` > `0.2.10-prNNN` > `0.2.9`
  (owner decision, #135: keep the hyphen semver stamp — do not change
  it; tilde `0.2.10~prNNN` is Debian-style, not semver, and a dot form
  would sort after `0.2.10`). PR number resolved from the HEAD
  commit via the GitHub API (refs #751); `g<shortsha>` if no PR
  is associated (direct commit), never `pr0`, and the squash
  title must still end `(refs #issue) (#PR)`) and publishes
  it to the rolling `dev` prerelease, replacing the previous
  asset. Download it with plain `wget` — no GitHub login
  (Actions artifacts need one and 404 for `wget`):

  ```sh
  wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz
  wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/herdr-rtui-0.2.16.vsix
  wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/SHA256SUMS.txt
  sha256sum -c SHA256SUMS.txt
  tar xzf herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz
  ./herdr-rtui-v*/herdr-rtui --version
  ```

  Manual `release` run (default `full=false`) rebuilds and
  republishes one on demand. It is a prerelease, never
  "Latest"; no npm, never all platforms for dev. No Android
  APK for dev (refs #415): Android builds only on `v*` tags
  (formal release) or manual dispatch
  (`gh workflow run android.yml`, or Actions UI) when a phone
  test is needed; a manual dispatch from `main` publishes the
  APK to the `dev` prerelease as an explicit escape hatch,
  and the next automatic dev publish removes it again.
  Fuller tests are manual too:
  `gh workflow run test.yml -f full=true` (cross-platform +
  Android check), or the Actions UI equivalent.
- Changelog: PRs add `changelog.d/<issue>.md` fragments (EN + 繁中),
  never hand-edit `CHANGELOG.md` Unreleased or the generated docs
  What's new section. At release, assemble (dry-run first):
  `python3 scripts/changelog.py assemble --version V --date YYYY-MM-DD --write`
  — merges Unreleased + fragments into the dated section, deletes
  fragments, regenerates What's new. Gate: `scripts/changelog.py check`
  (CI + verify-real); format in `changelog.d/README.md`.
- Full, only when a human says ready: manual `test` run
  `full=true` (all platforms), manual `release` run
  `full=true` + tag (the next patch the dev builds were
  prereleases of, e.g. `v0.2.10`), verify assets, then manual
  `npm-publish` run. npm never auto-publishes on release.
  Sync `Cargo.toml` / npm / status lines to the release in the
  prep PR and tag the prep merge commit right after it lands
  (refs #797): dev stamps then roll to the following patch
  with no patch skipped. Do not let other merges land between
  prep merge and tag, or dev would run ahead of the formal
  release.

## Original v0.1.0 gate (historical)

**Gate:** tag `v0.1.0` only after herdr-rtui runs against a real,
running herdr-core (`hc`) — issue #3. The release workflow
(`.github/workflows/release.yml`) exists but must not be run for
a real tag until every box below is checked. There is no
published release yet; the workspace version is already `0.1.0`
(root `Cargo.toml`, inherited by all crates), so tagging needs
no version edit.

## 1. Real-hc test (the gate)

On a machine with `hc` installed and a core running (or let
`hc run` start one). From a checkout of this repo:

```sh
scripts/test-real-hc.sh 2>&1 | tee /tmp/herdr-rtui-real-hc.log
```

The script is safe: it creates one throwaway named terminal
(`rtui-check`), echoes into it, and removes it at the end. It
never touches other terminals. Expected, in order:

- [ ] `hc --version` prints a version; `hc server status`
      (or the first `hc run`) succeeds.
- [ ] `hc run --bg --name rtui-check sh -c 'echo hello-from-rtui-check; sleep 600'`
      (or the script's equivalent) creates a terminal;
      `hc ls` lists it with an address like `t7`.
- [ ] `cargo run -p herdr-rtui -- --check` prints
      `hc connected (<socket path>)` — **not** demo data — and
      lists the real terminal (address + name) and machines.
      This verifies `terminal.list` / `machine.list` decoding
      and the socket search order (`$HC_SOCKET`, session paths).
- [ ] `cargo run -p herdr-rtui -- --snapshot` frame shows the
      real terminal in the sidebar and its output
      (`hello-from-rtui-check`) in the PTY pane
      (`terminal.read` decoding).
- [ ] Interactive TUI (`cargo run -p herdr-rtui`): select the
      terminal (j/k), Enter focuses the pane, type
      `echo sent-from-rtui`, Enter submits. The pane shows the
      echoed line within a few seconds (`terminal.send`; it
      waits for draft/quiet, so a delay is normal). Esc
      unfocuses (never quits), Ctrl+B q quits, terminal restored cleanly.
- [ ] Live events: with the TUI open, in another shell run
      `hc run --bg --name rtui-check-2 sleep 60` — the sidebar
      gains the terminal without pressing `r`, and the status
      bar shows `events: live`. `hc kill rtui-check-2` (or
      `hc rm` once finished) removes it from the sidebar.
- [ ] Cleanup: `hc kill rtui-check`, `hc rm rtui-check` if it
      lingers as finished; `hc ls` back to its previous state.

If any step fails, capture the exact `--check` output and the
socket path it tried; that is the bug report for #3. Fix
decoding in `crates/herdr-rtui/src/hc.rs`, add a mock-socket
test pinning the real shape, and re-run this list from the top.

## 2. Pre-tag checks

- [ ] `cargo test --workspace` passes.
- [ ] `cargo test --workspace --no-default-features` passes.
- [ ] `cargo run -p herdr-rtui -- --check --demo` and
      `--snapshot --demo` succeed.
- [ ] `cargo run -p convert-mod -- mods/example-convert/input.js`
      prints the four-group report and exits 2 (unsupported
      findings in the fixture are expected).
- [ ] CI green on `main`: test, snapshot, pages workflows.
- [ ] README status line and CHANGELOG 0.1.0 section match
      reality (remove the "unreleased / gated" banner and add
      the release date when tagging).
- [ ] No private, company, or machine-specific details in the
      tree, README, page, or release notes. Public wording
      stays generic (headless / no-GPU machines).

## 3. Tag and release

Only after sections 1–2 pass:

```sh
git tag v0.1.0
git push origin v0.1.0
```

(or run the release workflow manually with tag input `v0.1.0`).
The workflow tests, builds glibc + musl-static x86_64 binaries
(`herdr-rtui` and `convert-mod`), packages tarballs with
README, CHANGELOG, and mods, writes `SHA256SUMS.txt`,
smoke-tests both tarballs, and publishes the GitHub Release
with generated notes.

- [ ] Release page shows both tarballs + `SHA256SUMS.txt`.
- [ ] VS Code `.vsix` asset present at the matching version
      (`herdr-rtui-<version>.vsix`, dev and formal; covered by
      `SHA256SUMS.txt`; `scripts/package-vsix.py` fails the job
      on version mismatch).
- [ ] Download the musl tarball on a clean machine, verify the
      checksum, run `./herdr-rtui --version` (prints `0.1.0`)
      and `--check` against `hc` once more from the tarball.
- [ ] Close issue #3 with the real-hc evidence (commands +
      output summary, no private details).

## 4. Rollback

If the released binaries misbehave against real `hc`:

1. Mark the GitHub Release as pre-release (or delete the
   release and the `v0.1.0` tag) so nobody installs it as
   stable: `git push origin :refs/tags/v0.1.0` after deleting
   the release in the UI.
2. Reopen #3 with the failing evidence; fix on `main` with a
   mock-socket regression test.
3. Re-run section 1 in full, then tag `v0.1.1` (bump the
   workspace version in root `Cargo.toml` and add a CHANGELOG
   section) instead of reusing `v0.1.0`.
