'use strict';

// Shared platform -> GitHub release asset mapping.
// Used by both the postinstall downloader and the bin wrappers so
// they can never disagree about where the binary lives.

const TARGETS = {
  'linux-x64': { target: 'x86_64-unknown-linux-gnu', archive: 'tar.gz', exe: '' },
  'darwin-arm64': { target: 'aarch64-apple-darwin', archive: 'tar.gz', exe: '' },
  'darwin-x64': { target: 'x86_64-apple-darwin', archive: 'tar.gz', exe: '' },
  'win32-x64': { target: 'x86_64-pc-windows-msvc', archive: 'zip', exe: '.exe' },
};

// Extra targets a user can force with HERDR_RTUI_TARGET, e.g. musl
// Linux (Alpine / old glibc) where the gnu binary will not run.
const FORCED_TARGETS = {
  'x86_64-unknown-linux-gnu': { target: 'x86_64-unknown-linux-gnu', archive: 'tar.gz', exe: '' },
  'x86_64-unknown-linux-musl': { target: 'x86_64-unknown-linux-musl', archive: 'tar.gz', exe: '' },
  'aarch64-apple-darwin': { target: 'aarch64-apple-darwin', archive: 'tar.gz', exe: '' },
  'x86_64-apple-darwin': { target: 'x86_64-apple-darwin', archive: 'tar.gz', exe: '' },
  'x86_64-pc-windows-msvc': { target: 'x86_64-pc-windows-msvc', archive: 'zip', exe: '.exe' },
};

function resolveTarget(platform = process.platform, arch = process.arch, env = process.env) {
  const forced = env.HERDR_RTUI_TARGET;
  if (forced) {
    const hit = FORCED_TARGETS[forced];
    if (!hit) {
      return {
        error:
          `HERDR_RTUI_TARGET=${forced} is not a known target. ` +
          `Known: ${Object.keys(FORCED_TARGETS).join(', ')}`,
      };
    }
    return hit;
  }
  const hit = TARGETS[`${platform}-${arch}`];
  if (hit) return hit;
  return {
    error:
      `herdr-rtui has no prebuilt npm binary for ${platform}-${arch}.\n` +
      'Supported via npm: linux-x64 (glibc; set HERDR_RTUI_TARGET=x86_64-unknown-linux-musl ' +
      'for musl/Alpine/old glibc), darwin-arm64, darwin-x64, win32-x64.\n' +
      'Alternatives: download a release archive (incl. Android/Termux arm64) from ' +
      'https://github.com/jshawnwang/herdr-rtui/releases or build from source: ' +
      'cargo build --release -p herdr-rtui (see the user guide). ' +
      'Termux is not supported via npm; use scripts/install-termux.sh.',
  };
}

module.exports = { TARGETS, FORCED_TARGETS, resolveTarget };
