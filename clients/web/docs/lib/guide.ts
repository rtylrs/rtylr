import fs from 'node:fs';
import path from 'node:path';
import type {
  GuideDocsPage,
  GuideDocsTopic,
} from '../../../packages/guide/src/catalogue/catalogue.ts';
import { localPath, type DocLanguage } from './languages';
import { parseBody, type Heading } from './markdown';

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

const escapeHtml = (text: string): string =>
  text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

// The page and its contents list both come from here, so they cannot differ.
function renderGuidePage(page: GuideDocsPage, language: DocLanguage) {
  // Reserved first, so no heading in the text can take the id of a section.
  const takenIds = new Set(page.sections.map(({ anchor }) => anchor));
  const headings: Heading[] = [];
  const topicText = ({ summary, body, more }: GuideDocsTopic, headingShift: number) => {
    let html = `<p class="guide-summary">${escapeHtml(summary)}</p>\n`;
    for (const markdown of [body, more]) {
      const parsed = parseBody(markdown, { takenIds, headingShift });
      headings.push(...parsed.headings);
      html += parsed.html;
    }
    return html;
  };

  const topic = page.text[language];
  let html = `<h1>${escapeHtml(topic.title)}</h1>\n${topicText(topic, 0)}`;
  for (const { anchor, text } of page.sections) {
    const section = text[language];
    headings.push({ title: section.title, id: anchor, level: 2 });
    html += `<h2 id="${anchor}">${escapeHtml(section.title)}</h2>\n${topicText(section, 1)}`;
  }
  return { html, contents: headings.filter(({ level }) => level === 2) };
}

/** The whole page, with one section per child topic. Search and the portal link to the section ids. */
export function guidePageHtml(page: GuideDocsPage, language: DocLanguage): string {
  return renderGuidePage(page, language).html;
}

export function guidePageContents(page: GuideDocsPage, language: DocLanguage): Heading[] {
  return renderGuidePage(page, language).contents;
}
