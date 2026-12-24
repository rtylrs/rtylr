// Prints the till app's version after checking that every file agrees on it.
// Usage: node scripts/release-version.mjs [--newer-than <latest.json>]
import { readFile } from 'node:fs/promises';

const root = new URL('../', import.meta.url);
const text = (file) => readFile(new URL(file, root), 'utf8');
const jsonVersion = async (file) => JSON.parse(await text(file)).version;

const versions = {
  'package.json': await jsonVersion('package.json'),
  'src/app.json': await jsonVersion('src/app.json'),
  'core/tauri.conf.json': await jsonVersion('core/tauri.conf.json'),
  'core/Cargo.toml': (await text('core/Cargo.toml')).match(/^version = "(.+)"/m)?.[1],
  'core/Cargo.lock': (await text('core/Cargo.lock')).match(
    /name = "rtylr-pos"\r?\nversion = "(.+)"/,
  )?.[1],
};

const fail = (message) => {
  console.error(message);
  process.exit(1);
};

const version = versions['package.json'];
if (!/^\d+\.\d+\.\d+$/.test(version)) fail(`not a release version: ${version}`);
if (new Set(Object.values(versions)).size !== 1) {
  fail(`the till app's versions differ: ${JSON.stringify(versions)}`);
}

const [flag, livePath] = process.argv.slice(2);
if (flag === '--newer-than') {
  const live = JSON.parse(await readFile(livePath, 'utf8')).version;
  const [a, b] = [version, live].map((v) => v.split('.').map(Number));
  const step = a.map((n, i) => n - b[i]).find((difference) => difference !== 0) ?? 0;
  if (!(step > 0)) fail(`${version} is not newer than the published ${live}, so no till would update`);
}

console.log(version);
