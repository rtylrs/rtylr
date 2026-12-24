// Copies the built installers and their signatures into one folder, under names
// that are safe in a URL. Usage: node scripts/collect-installers.mjs <bundle-dir> <out-dir> <version>
import { copyFile, mkdir, readdir } from 'node:fs/promises';
import path from 'node:path';

const [bundleDir, outDir, version] = process.argv.slice(2);
if (!bundleDir || !outDir || !version) {
  console.error('usage: collect-installers.mjs <bundle-dir> <out-dir> <version>');
  process.exit(1);
}

const wanted = /\.(dmg|exe|msi|deb|rpm|AppImage|app\.tar\.gz)(\.sig)?$/;

// Tauri leaves the version out of the macOS archive's name. The downloads are
// cached for good, so without it a Mac could be served the previous release.
const publicName = (file) =>
  file.replaceAll(' ', '.').replace(/(?<!_aarch64)\.app\.tar\.gz/, `_${version}_aarch64.app.tar.gz`);

await mkdir(outDir, { recursive: true });
const folders = (await readdir(bundleDir, { withFileTypes: true })).filter((e) => e.isDirectory());
let copied = 0;
for (const { name: folder } of folders) {
  for (const entry of await readdir(path.join(bundleDir, folder), { withFileTypes: true })) {
    if (!entry.isFile() || !wanted.test(entry.name) || !(entry.name.includes(version) || /\.app\.tar\.gz/.test(entry.name))) continue;
    const name = publicName(entry.name);
    await copyFile(path.join(bundleDir, folder, entry.name), path.join(outDir, name));
    console.log(name);
    copied += 1;
  }
}
if (copied === 0) {
  console.error(`no installers for ${version} in ${bundleDir}`);
  process.exit(1);
}
