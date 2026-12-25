import { marked } from 'marked';

export function slugifyHeading(value: string) {
  return value
    .toLowerCase()
    .trim()
    .replace(/[`*_]/g, '')
    .replace(/[^\p{L}\p{M}\p{N}\s-]/gu, '')
    .replace(/\s+/g, '-')
    .replace(/-+/g, '-');
}

export type Heading = { title: string; id: string; level: number };

type RenderOptions = {
  takenIds?: Set<string>; // ids the page already uses; the ids of this text are added
  headingShift?: number; // how many levels every heading moves down
};

// The page and its table of contents both read their heading ids from here.
export function parseBody(body: string, { takenIds = new Set(), headingShift = 0 }: RenderOptions = {}) {
  const headings: Heading[] = [];
  const renderer = new marked.Renderer();
  renderer.heading = ({ tokens, depth, text }) => {
    const slug = slugifyHeading(text);
    let id = slug;
    for (let count = 2; takenIds.has(id); count += 1) id = `${slug}-${count}`;
    takenIds.add(id);
    const level = Math.min(depth + headingShift, 6);
    headings.push({ title: text.replace(/[`*_]/g, '').trim(), id, level });
    return `<h${level} id="${id}">${renderer.parser.parseInline(tokens)}</h${level}>\n`;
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
