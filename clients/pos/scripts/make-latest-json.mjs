// Writes `latest.json`, the file an installed till reads to find an update.
// Usage: node scripts/make-latest-json.mjs <installers-dir> <version>
import { readdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';

const ASSETS_URL = 'https://pos-download-assets.rtylr.com';

// A till looks for the kind of installer it came from, then for the plain
// platform, so a platform missing here is a till that never updates.
const targets = [
  [/\.app\.tar\.gz$/, ['darwin-aarch64', 'darwin-aarch64-app']],
  [/\.AppImage$/, ['linux-x86_64', 'linux-x86_64-appimage']],
  [/\.deb$/, ['linux-x86_64-deb']],
  [/\.rpm$/, ['linux-x86_64-rpm']],
  [/\.msi$/, ['windows-x86_64', 'windows-x86_64-msi']],
  [/-setup\.exe$/, ['windows-x86_64-nsis']],
];

const [dir, version] = process.argv.slice(2);
if (!dir || !version) {
  console.error('usage: make-latest-json.mjs <installers-dir> <version>');
  process.exit(1);
}

// Both are minisign files in base64: the second line starts with a two-byte
// algorithm, then the eight-byte id of the key.
const keyId = (encoded) => {
  const line = Buffer.from(encoded, 'base64').toString('utf8').split('\n')[1] ?? '';
  return Buffer.from(line, 'base64').subarray(2, 10).toString('hex');
};
const tauriConfig = new URL('../core/tauri.conf.json', import.meta.url);
const tillKey = keyId(JSON.parse(await readFile(tauriConfig, 'utf8')).plugins.updater.pubkey);

const files = await readdir(dir);
const platforms = {};
for (const [pattern, keys] of targets) {
  const matches = files.filter((file) => pattern.test(file));
  if (matches.length !== 1 || !files.includes(`${matches[0]}.sig`)) {
    console.error(`expected one signed installer for ${keys.join(', ')}, found: ${matches.join(', ') || 'none'}`);
    process.exit(1);
  }
  const signature = (await readFile(path.join(dir, `${matches[0]}.sig`), 'utf8')).trim();
  if (keyId(signature) !== tillKey) {
    console.error(`${matches[0]} is signed with a key that tills do not trust`);
    process.exit(1);
  }
  for (const key of keys) {
    platforms[key] = { signature, url: `${ASSETS_URL}/${encodeURIComponent(matches[0])}` };
  }
}

const manifest = {
  version,
  notes: `rtylr POS ${version}`,
  pub_date: new Date().toISOString(),
  platforms,
};
await writeFile(path.join(dir, 'latest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`latest.json: ${version} for ${Object.keys(platforms).join(', ')}`);
