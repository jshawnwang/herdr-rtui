'use strict';

// Postinstall: download the prebuilt herdr-rtui release archive for
// this platform from GitHub Releases, verify its SHA-256 against
// the release's SHA256SUMS.txt, and unpack the binaries into
// vendor/<target>/. No runtime dependencies: https + crypto from
// Node, `tar` for .tar.gz, PowerShell Expand-Archive for .zip.
//
// Env:
//   HERDR_RTUI_SKIP_DOWNLOAD=1  skip (CI, packaging, offline)
//   HERDR_RTUI_VERSION=0.2.0    download a different release tag
//   HERDR_RTUI_TARGET=...       force a target (e.g. musl Linux)

const fs = require('fs');
const os = require('os');
const path = require('path');
const https = require('https');
const crypto = require('crypto');
const { spawnSync } = require('child_process');
const { resolveTarget } = require('../lib/platform');

const REPO = 'jshawnwang/herdr-rtui';

function download(url, redirects = 0) {
  return new Promise((resolve, reject) => {
    if (redirects > 5) return reject(new Error(`too many redirects for ${url}`));
    https
      .get(url, { headers: { 'user-agent': 'herdr-rtui-npm-installer' } }, (res) => {
        if ([301, 302, 303, 307, 308].includes(res.statusCode) && res.headers.location) {
          res.resume();
          return resolve(download(res.headers.location, redirects + 1));
        }
        if (res.statusCode !== 200) {
          res.resume();
          return reject(new Error(`GET ${url} -> HTTP ${res.statusCode}`));
        }
        const chunks = [];
        res.on('data', (c) => chunks.push(c));
        res.on('end', () => resolve(Buffer.concat(chunks)));
        res.on('error', reject);
      })
      .on('error', reject);
  });
}

function findFile(dir, name) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      const hit = findFile(full, name);
      if (hit) return hit;
    } else if (entry.name === name) {
      return full;
    }
  }
  return null;
}

function findDir(dir, name) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const full = path.join(dir, entry.name);
    if (entry.name === name) return full;
    const hit = findDir(full, name);
    if (hit) return hit;
  }
  return null;
}

function extract(archivePath, archiveKind, destDir) {
  let result;
  if (archiveKind === 'zip') {
    // #87: paths ride the environment, never string interpolation
    // into the PowerShell command, so a quote in TMP/username     
    // (e.g. O'Brien) cannot break or inject into it.
    result = spawnSync(
      'powershell.exe',
      ['-NoProfile', '-Command',
       'Expand-Archive -LiteralPath $env:HERDR_RTUI_ARCHIVE -DestinationPath $env:HERDR_RTUI_DEST -Force'],
      { stdio: 'inherit', env: { ...process.env, HERDR_RTUI_ARCHIVE: archivePath, HERDR_RTUI_DEST: destDir } }
    );
  } else {
    result = spawnSync('tar', ['-xzf', archivePath, '-C', destDir], { stdio: 'inherit' });
  }
  if (result.error || result.status !== 0) {
    throw new Error(
      `failed to extract ${path.basename(archivePath)} ` +
        `(${archiveKind === 'zip' ? 'PowerShell Expand-Archive' : 'tar'} ` +
        `${result.error ? result.error.message : 'exit ' + result.status})`
    );
  }
}

async function main() {
  if (process.env.HERDR_RTUI_SKIP_DOWNLOAD === '1') {
    console.log('herdr-rtui: HERDR_RTUI_SKIP_DOWNLOAD=1, skipping binary download.');
    return;
  }
  const resolved = resolveTarget();
  if (resolved.error) {
    console.error(resolved.error);
    process.exit(1);
  }
  const pkg = require('../package.json');
  const version = (process.env.HERDR_RTUI_VERSION || pkg.version).replace(/^v/, '');
  const tag = `v${version}`;
  const asset = `herdr-rtui-${tag}-${resolved.target}.${resolved.archive}`;
  const base = `https://github.com/${REPO}/releases/download/${tag}`;

  console.log(`herdr-rtui: downloading ${asset} ...`);
  const [archive, sums] = await Promise.all([
    download(`${base}/${asset}`),
    download(`${base}/SHA256SUMS.txt`),
  ]);

  const expected = sums
    .toString('utf8')
    .split(/\r?\n/)
    .map((line) => line.trim().split(/\s+/))
    .find((parts) => parts[1] === asset || parts[1] === `*${asset}`);
  if (!expected) {
    throw new Error(`SHA256SUMS.txt for ${tag} has no entry for ${asset}; refusing to install unverified binary.`);
  }
  const actual = crypto.createHash('sha256').update(archive).digest('hex');
  if (actual !== expected[0].toLowerCase()) {
    throw new Error(`SHA-256 mismatch for ${asset}: expected ${expected[0]}, got ${actual}. Refusing to install.`);
  }
  console.log('herdr-rtui: SHA-256 verified.');

  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'herdr-rtui-'));
  try {
    const archivePath = path.join(tmp, asset);
    fs.writeFileSync(archivePath, archive);
    const unpacked = path.join(tmp, 'unpacked');
    fs.mkdirSync(unpacked);
    extract(archivePath, resolved.archive, unpacked);

    const vendorDir = path.join(__dirname, '..', 'vendor', resolved.target);
    fs.mkdirSync(vendorDir, { recursive: true });
    for (const name of ['herdr-rtui', 'convert-mod']) {
      const src = findFile(unpacked, name + resolved.exe);
      if (!src) throw new Error(`${asset} does not contain ${name}${resolved.exe}`);
      const dest = path.join(vendorDir, name + resolved.exe);
      fs.copyFileSync(src, dest);
      if (!resolved.exe) fs.chmodSync(dest, 0o755);
    }
    // #127: bundled herdr-core (Apache-2.0) beside herdr-rtui,
    // when the archive has it (not Windows). Exe-adjacent
    // discovery finds it; user-installed hc still wins.
    const core = findFile(unpacked, 'herdr-core' + resolved.exe);
    if (core) {
      const dest = path.join(vendorDir, 'herdr-core' + resolved.exe);
      fs.copyFileSync(core, dest);
      if (!resolved.exe) fs.chmodSync(dest, 0o755);
      const licenses = findDir(unpacked, 'licenses');
      if (licenses) {
        fs.cpSync(licenses, path.join(vendorDir, 'licenses'), { recursive: true });
      }
      console.log('herdr-rtui: bundled herdr-core installed beside herdr-rtui.');
    }
    // Ship the example mods next to the binaries, like the archive.
    const modsDir = findDir(unpacked, 'mods');
    if (modsDir) {
      fs.cpSync(modsDir, path.join(vendorDir, 'mods'), { recursive: true });
    }
    console.log(`herdr-rtui ${tag} installed for ${resolved.target}. Try: herdr-rtui`);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(`herdr-rtui postinstall failed: ${err.message}`);
  console.error(
    'Retry with: npm rebuild herdr-rtui --foreground-scripts\n' +
      'Or download an archive manually: https://github.com/jshawnwang/herdr-rtui/releases'
  );
  process.exit(1);
});
