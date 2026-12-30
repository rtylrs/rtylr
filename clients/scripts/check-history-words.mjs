#!/usr/bin/env node
/**
 * Fails when the server writes a POS History event that the Portal or the till
 * has no words for, which both would show as "Other activity".
 *
 * The server has no single list of its events, so this reads them out of the
 * Rust source: every quoted code that starts with a word from FIRST_WORDS, in
 * the crates that touch the History table, outside test files. A code put
 * together at run time, or one with a new first word, is not seen.
 *
 * Usage: node clients/scripts/check-history-words.mjs
 */
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const FIRST_WORDS =
  'cash|customer|device|gift_card|history|kitchen|order|people|print|register|sale|session|stock';
const CODE = new RegExp(`(["'])((?:${FIRST_WORDS})(?:\\.[a-z_]+)+)\\1`, 'g');
const LANGUAGES = ['en', 'ar', 'fr'];
const APPS = [
  { file: (lang) => `clients/app/src/locales/${lang}/posHistory.json`, words: (json) => json },
  {
    file: (lang) => `clients/pos/src/locales/${lang}/translation.json`,
    words: (json) => json.history,
  },
];

const slashed = (path) => relative(ROOT, path).replaceAll('\\', '/');

function crates() {
  return ['contexts', 'crates', 'apps'].flatMap((folder) => {
    const path = join(ROOT, 'services/onion', folder);
    return readdirSync(path)
      .map((name) => join(path, name, 'src'))
      .filter((src) => existsSync(src));
  });
}

function sources(crate) {
  return readdirSync(crate, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.endsWith('.rs'))
    .map((entry) => join(entry.parentPath, entry.name))
    .filter((path) => !/test/.test(relative(crate, path)))
    .map((path) => ({ path: slashed(path), text: readFileSync(path, 'utf8') }));
}

const written = new Map();
for (const crate of crates()) {
  const files = sources(crate);
  if (!files.some(({ text }) => /pos_audit_log|pos_history/.test(text))) continue;
  for (const { path, text } of files)
    for (const [, , code] of text.matchAll(CODE)) if (!written.has(code)) written.set(code, path);
}
if (written.size === 0) {
  console.error('Found no History events in services/onion. Has the source moved?');
  process.exit(1);
}

let missing = 0;
for (const app of APPS)
  for (const lang of LANGUAGES) {
    const file = app.file(lang);
    const { actions } = app.words(JSON.parse(readFileSync(join(ROOT, file), 'utf8')));
    for (const [code, source] of written) {
      const key = code.replaceAll('.', '_');
      if (actions[key]) continue;
      missing += 1;
      console.error(`${code} (written in ${source}) has no words: add actions.${key} to ${file}`);
    }
  }
if (missing > 0) process.exit(1);
console.log(`The Portal and the till have words for all ${written.size} History events.`);
