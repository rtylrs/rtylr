import fs from 'node:fs';
import path from 'node:path';
import type { GuideDocsPage } from '../../../packages/guide/src/catalogue/catalogue.ts';
import { localPath, type DocLanguage } from './languages';

const DATA_FILE = '../../packages/guide/src/generated/docs.json';

export function getGuidePages(): GuideDocsPage[] {
  const file = path.join(process.cwd(), DATA_FILE);
  if (!fs.existsSync(file)) {
    throw new Error(`${file} is missing. Run: pnpm --filter @voxire/guide build`);
  }
  // Written by the guide build from this same type.
  const pages: GuideDocsPage[] = JSON.parse(fs.readFileSync(file, 'utf8'));
  return pages;
}

export function getGuidePage(slug: string[]): GuideDocsPage | undefined {
  const id = slug.join('.');
  return getGuidePages().find((page) => page.id === id);
}

export const guidePagePath = (language: DocLanguage, id: string): string =>
  localPath(language, `/guide/${id.split('.').join('/')}/`);

/** Every module that has pages, with its pages, in the order the guide lists them. */
export function getGuideModules(): { module: string; pages: GuideDocsPage[] }[] {
  const modules = new Map<string, GuideDocsPage[]>();
  for (const page of getGuidePages()) {
    modules.set(page.module, [...(modules.get(page.module) ?? []), page]);
  }
  return [...modules].map(([module, pages]) => ({ module, pages }));
}
