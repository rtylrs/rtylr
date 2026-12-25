import fs from 'node:fs';
import path from 'node:path';
import type { GuideDocsPage } from '../../../packages/guide/src/catalogue/catalogue.ts';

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
