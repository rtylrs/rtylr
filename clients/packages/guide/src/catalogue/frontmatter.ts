export interface ParsedTopicFile {
  title: string;
  summary: string;
  sources: string[]; // repo-relative paths; may be empty outside English
  sections: string[]; // child topic names of a page, in on-screen order
  body: string; // Markdown before the first "## " heading, trimmed
  more: string; // Markdown from the first "## " heading on, or ""
}

const FRONT_MATTER = /^---\n([\s\S]*?)\n---(?:\n|$)/;

export function parseTopicFile(text: string): ParsedTopicFile {
  const normalized = text.replace(/\r\n/g, '\n');
  const match = FRONT_MATTER.exec(normalized);
  if (!match) throw new Error('missing front matter');

  const { title, summary, sources, sections } = parseHeader(match[1]);
  if (!title) throw new Error('missing title');
  if (!summary) throw new Error('missing summary');

  const content = normalized.slice(match[0].length);
  const split = moreStart(content);
  const body = content.slice(0, split).trim();
  if (!body) throw new Error('empty body');

  return { title, summary, sources, sections, body, more: content.slice(split).trim() };
}

const HEADING = /^ {0,3}#{1,6}(?:\s|$)/;

// Index of the first "## " heading outside a fenced code block, else the length.
// Any other heading before it would skip a level on the docs page.
function moreStart(content: string): number {
  let fence = '';
  let offset = 0;

  for (const line of content.split('\n')) {
    const [, marker = '', info = ''] = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(line) ?? [];
    if (!fence) {
      if (line.startsWith('## ')) return offset;
      if (HEADING.test(line)) throw new Error('the first heading must start with "## "');
      fence = marker;
    } else if (marker.startsWith(fence) && !info.trim()) {
      fence = '';
    }
    offset += line.length + 1;
  }

  return content.length;
}

type Header = Pick<ParsedTopicFile, 'title' | 'summary' | 'sources' | 'sections'>;

function parseHeader(header: string): Header {
  let title = '';
  let summary = '';
  const sources: string[] = [];
  const sections: string[] = [];
  let list: string[] | undefined;

  for (const line of header.split('\n')) {
    const item = /^\s*-\s+(.+)$/.exec(line);
    if (list && item) {
      list.push(unquote(item[1].trim()));
      continue;
    }

    const colon = line.indexOf(':');
    if (colon === -1) continue;
    const key = line.slice(0, colon).trim();
    const value = unquote(line.slice(colon + 1).trim());
    list = key === 'sources' ? sources : key === 'sections' ? sections : undefined;
    if (key === 'title') title = value;
    if (key === 'summary') summary = value;
  }

  return { title, summary, sources, sections };
}

// Only a value wholly inside one pair: `"Save" and "Cancel"` keeps its quotes.
function unquote(value: string): string {
  return value.replace(/^(["'])((?:(?!\1).)*)\1$/, '$2');
}
