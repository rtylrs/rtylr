// Builds the updater manifest (`latest.json`, Tauri format) from packaged,
// signed artifacts. Usage: node make-latest-json.mjs <artifact-dir> <version> <base-url>
import { readdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';

const [dir, version, baseUrl] = process.argv.slice(2);
if (!dir || !version || !baseUrl) {
  console.error('usage: make-latest-json.mjs <artifact-dir> <version> <base-url>');
  process.exit(1);
}

// Manifest key → artifact suffix; the first match per key wins.
const targets = [
  ['darwin-aarch64', /\.app\.tar\.gz$/i],
  ['windows-x86_64', /-setup\.exe$|_x64-setup\.exe$|\.exe$/i],
  ['windows-x86_64-msi', /\.msi$/i],
  ['linux-x86_64', /\.appimage$/i],
];

const files = await readdir(dir);
const platforms = {};
for (const [key, pattern] of targets) {
  const artifact = files.find((f) => pattern.test(f) && !f.endsWith('.sig'));
  if (!artifact) continue;
  const sigFile = `${artifact}.sig`;
  if (!files.includes(sigFile)) {
    console.error(`missing signature for ${artifact}`);
    process.exit(1);
  }
  platforms[key] = {
    signature: (await readFile(path.join(dir, sigFile), 'utf8')).trim(),
    url: `${baseUrl.replace(/\/+$/, '')}/${encodeURIComponent(artifact)}`,
  };
}
if (Object.keys(platforms).length === 0) {
  console.error('no updater artifacts found');
  process.exit(1);
}
const manifest = { version, notes: `RTYLR ${version}`, pub_date: new Date().toISOString(), platforms };
await writeFile(path.join(dir, 'latest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`latest.json: ${Object.keys(platforms).join(', ')}`);
