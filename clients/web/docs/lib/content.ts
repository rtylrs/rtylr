import fs from 'node:fs';
import path from 'node:path';
import { marked } from 'marked';
import { getGuidePages } from './guide';
import { localPath, type DocLanguage } from './languages';

export type Doc = {
  slug: string[];
  route: string;
  title: string;
  description: string;
  body: string;
};

export type SearchEntry = {
  title: string;
  description: string;
  route: string;
};

const docsRoot = path.join(process.cwd(), 'docs');

function stripFrontmatter(value: string) {
  return value.replace(/^---[\s\S]*?---\s*/, '').trim();
}

function titleFromContent(value: string, fallback: string) {
  const heading = stripFrontmatter(value).match(/^#\s+(.+)$/m)?.[1];
  return heading?.trim() ?? fallback;
}

function descriptionFromContent(value: string) {
  const paragraphs = stripFrontmatter(value)
    .split(/\n\s*\n/)
    .map((paragraph) => paragraph.trim())
    .filter((paragraph) => paragraph && !paragraph.startsWith('#') && !paragraph.startsWith('```'))
    .map((paragraph) => paragraph.replace(/[*_`]/g, '').trim());

  return paragraphs[0]?.slice(0, 160) ?? 'rtylr documentation.';
}

function collectContentFiles(directory: string): string[] {
  return fs.readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const absolutePath = path.join(directory, entry.name);
    if (entry.isDirectory()) return collectContentFiles(absolutePath);
    return entry.name.endsWith('.txt') ? [absolutePath] : [];
  });
}

function routeForFile(absolutePath: string) {
  const relativePath = path.relative(docsRoot, absolutePath).replace(/\.txt$/, '');
  const segments = relativePath.split(path.sep);
  if (segments.at(-1) === 'index') segments.pop();
  return `/${segments.join('/')}`.replace(/\/$/, '') || '/';
}

function slugForRoute(route: string) {
  return route === '/' ? [] : route.slice(1).split('/');
}

function loadDocs(): Doc[] {
  return collectContentFiles(docsRoot)
    .filter((file) => !file.includes(`${path.sep}public${path.sep}`))
    .map((file) => {
      const raw = fs.readFileSync(file, 'utf8');
      const route = routeForFile(file);
      return {
        slug: slugForRoute(route),
        route,
        title: titleFromContent(raw, path.basename(file, '.txt')),
        description: descriptionFromContent(raw),
        body: stripFrontmatter(raw),
      };
    })
    .sort((a, b) => a.route.localeCompare(b.route));
}

const docs = loadDocs();

export function getAllDocs() {
  return docs;
}

export function getDoc(slug: string[]) {
  const route = slug.length ? `/${slug.join('/')}` : '/';
  return docs.find((doc) => doc.route === route);
}

function guideSearchEntries(language: DocLanguage): SearchEntry[] {
  return getGuidePages().flatMap((page) => {
    const route = localPath(language, `/guide/${page.id.split('.').join('/')}/`);
    const { title, summary } = page.text[language];
    return [
      { title, description: summary, route },
      ...page.sections.map((section) => ({
        title: section.text[language].title,
        description: section.text[language].summary,
        route: `${route}#${section.anchor}`,
      })),
    ];
  });
}

/** The pages outside the guide are written in English only. */
export function getSearchEntries(language: DocLanguage): SearchEntry[] {
  const englishPages =
    language === 'en'
      ? docs
          .filter((doc) => doc.route !== '/')
          .map(({ title, description, route }) => ({ title, description, route }))
      : [];
  return [...englishPages, ...guideSearchEntries(language)];
}

export function slugifyHeading(value: string) {
  return value
    .toLowerCase()
    .trim()
    .replace(/[`*_]/g, '')
    .replace(/[^\p{L}\p{M}\p{N}\s-]/gu, '')
    .replace(/\s+/g, '-')
    .replace(/-+/g, '-');
}

// The page and its table of contents both read their heading ids from here.
function parseBody(body: string) {
  const headings: { title: string; id: string; level: number }[] = [];
  const taken = new Set<string>();
  const renderer = new marked.Renderer();
  renderer.heading = ({ tokens, depth, text }) => {
    const slug = slugifyHeading(text);
    let id = slug;
    for (let count = 2; taken.has(id); count += 1) id = `${slug}-${count}`;
    taken.add(id);
    headings.push({ title: text.replace(/[`*_]/g, '').trim(), id, level: depth });
    return `<h${depth} id="${id}">${renderer.parser.parseInline(tokens)}</h${depth}>\n`;
  };
  const html = marked.parse(body, { async: false, gfm: true, breaks: false, renderer });
  return { html, headings };
}

export function renderMarkdown(body: string) {
  return parseBody(body).html;
}

export function getTableOfContents(body: string) {
  return parseBody(body).headings.filter(({ level }) => level === 2 || level === 3);
}
