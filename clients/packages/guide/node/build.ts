// Node only: validates content/ and writes src/generated/. Never import from src/.
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  buildCatalogue,
  docsPages,
  GUIDE_LANGUAGES,
  type CatalogueResult,
  type CatalogueTopic,
} from '../src/catalogue/catalogue.ts';

import { PUBLISHED_PAGES } from '../src/catalogue/released.ts';

const packageDir = fileURLToPath(new URL('..', import.meta.url));
const repoRoot = join(packageDir, '../../..');
export const contentDir = join(packageDir, 'content');
const generatedDir = join(packageDir, 'src/generated');
const APP_SOURCE_DIRS = ['clients/app/src', 'clients/pos/src'];
const TOPIC_PROP = /(?<![\w-])(?:topic|guide)="([^"]+)"/g;

const listFiles = (dir: string, extension: string): string[] =>
  existsSync(dir)
    ? readdirSync(dir, { recursive: true, encoding: 'utf8' })
        .filter((name) => name.endsWith(extension))
        .map((name) => name.replace(/\\/g, '/'))
    : [];

function readContent(): Record<string, string> {
  return Object.fromEntries(
    listFiles(contentDir, '.md').map((name) => [name, readFileSync(join(contentDir, name), 'utf8')])
  );
}

function findUsedIds(): Set<string> {
  const used = new Set<string>();
  for (const sourceDir of APP_SOURCE_DIRS) {
    const dir = join(repoRoot, sourceDir);
    for (const name of listFiles(dir, '.tsx')) {
      for (const [, id] of readFileSync(join(dir, name), 'utf8').matchAll(TOPIC_PROP)) {
        used.add(id);
      }
    }
  }
  return used;
}

// Unchanged files are left alone, so a running dev server is not disturbed.
function writeIfChanged(path: string, text: string): void {
  if (existsSync(path) && readFileSync(path, 'utf8') === text) return;
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}

function write(topics: CatalogueTopic[]): void {
  const modules = [...new Set(topics.map((topic) => topic.module))];
  const json = new Map<string, string>();

  for (const language of GUIDE_LANGUAGES) {
    for (const name of modules) {
      const entries = topics
        .filter((topic) => topic.module === name)
        .map(({ id, text }) => {
          const { title, summary, body } = text[language];
          return [id, { title, summary, body }];
        });
      json.set(`${language}/${name}.json`, `${JSON.stringify(Object.fromEntries(entries))}\n`);
    }
  }

  // Read by the docs site. Outside the language folders, so the portal does not load it.
  const published = docsPages(topics).filter((page) => PUBLISHED_PAGES.includes(page.id));
  json.set('docs.json', `${JSON.stringify(published)}\n`);

  for (const name of listFiles(generatedDir, '.json')) {
    if (!json.has(name)) rmSync(join(generatedDir, name));
  }
  for (const [name, text] of json) writeIfChanged(join(generatedDir, name), text);

  const ids = topics.map((topic) => `'${topic.id}'`).join(' | ') || 'never';
  const moduleList = modules.map((name) => `'${name}'`).join(', ');
  writeIfChanged(
    join(generatedDir, 'topics.ts'),
    `export type GuideTopicId = ${ids};\nexport const GUIDE_MODULES = [${moduleList}] as const;\n`
  );
}

/** Reads content/ and validates it, without writing anything. */
export function readCatalogue(): CatalogueResult {
  return buildCatalogue(readContent(), findUsedIds(), (path) => existsSync(join(repoRoot, path)));
}

/** Writes nothing when there are errors. */
export function buildGuide(): { errors: string[]; warnings: string[] } {
  const { topics, errors, warnings } = readCatalogue();
  if (!errors.length) write(topics);
  return { errors, warnings };
}
