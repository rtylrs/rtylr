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
