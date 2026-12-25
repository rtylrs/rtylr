// Validates content/ and writes src/generated/. Run through Node's type stripping.
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  buildCatalogue,
  GUIDE_LANGUAGES,
  type CatalogueTopic,
} from '../src/catalogue/catalogue.ts';

const packageDir = fileURLToPath(new URL('..', import.meta.url));
const repoRoot = join(packageDir, '../../..');
const contentDir = join(packageDir, 'content');
const generatedDir = join(packageDir, 'src/generated');
const APP_SOURCE_DIRS = ['clients/app/src', 'clients/pos/src'];
const TOPIC_PROP = /(?<![\w-])(?:topic|guide)="([^"]+)"/g;

const listFiles = (dir: string, extension: string): string[] =>
  existsSync(dir)
    ? readdirSync(dir, { recursive: true, encoding: 'utf8' }).filter((name) =>
        name.endsWith(extension)
      )
    : [];

function readContent(): Record<string, string> {
  return Object.fromEntries(
    listFiles(contentDir, '.md').map((name) => [
      name.replaceAll('\\', '/'),
      readFileSync(join(contentDir, name), 'utf8'),
    ])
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

function write(topics: CatalogueTopic[]): void {
  const modules = [...new Set(topics.map((topic) => topic.module))];
  rmSync(generatedDir, { recursive: true, force: true });

  for (const language of GUIDE_LANGUAGES) {
    const dir = join(generatedDir, language);
    mkdirSync(dir, { recursive: true });
    for (const name of modules) {
      const entries = topics
        .filter((topic) => topic.module === name)
        .map(({ id, text }) => {
          const { title, summary, body } = text[language];
          return [id, { title, summary, body }];
        });
      writeFileSync(join(dir, `${name}.json`), `${JSON.stringify(Object.fromEntries(entries))}\n`);
    }
  }

  // Written last: ensure-guide.sh reads its timestamp as "the output is complete".
  const ids = topics.map((topic) => `'${topic.id}'`).join(' | ') || 'never';
  const moduleList = modules.map((name) => `'${name}'`).join(', ');
  writeFileSync(
    join(generatedDir, 'topics.ts'),
    `export type GuideTopicId = ${ids};\nexport const GUIDE_MODULES = [${moduleList}] as const;\n`
  );
}

const { topics, errors, warnings } = buildCatalogue(readContent(), findUsedIds(), (path) =>
  existsSync(join(repoRoot, path))
);

for (const warning of warnings) process.stderr.write(`guide warning: ${warning}\n`);
for (const error of errors) process.stderr.write(`guide error: ${error}\n`);

if (errors.length) process.exitCode = 1;
else write(topics);
