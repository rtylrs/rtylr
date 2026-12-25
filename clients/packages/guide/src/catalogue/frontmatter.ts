export interface ParsedTopicFile {
  title: string;
  summary: string;
  sources: string[]; // repo-relative paths; may be empty outside English
  body: string; // Markdown before the first "## " heading, trimmed
  more: string; // Markdown from the first "## " heading on, or ""
}

const FRONT_MATTER = /^---\n([\s\S]*?)\n---(?:\n|$)/;

export function parseTopicFile(text: string): ParsedTopicFile {
  const normalized = text.replace(/\r\n/g, '\n');
  const match = FRONT_MATTER.exec(normalized);
  if (!match) throw new Error('missing front matter');

  const { title, summary, sources } = parseHeader(match[1]);
  if (!title) throw new Error('missing title');
  if (!summary) throw new Error('missing summary');

  const content = normalized.slice(match[0].length);
  const split = moreStart(content);
  const body = content.slice(0, split).trim();
  if (!body) throw new Error('empty body');

  return { title, summary, sources, body, more: content.slice(split).trim() };
}

// Index of the first "## " heading outside a fenced code block, else the length.
function moreStart(content: string): number {
  let fence = '';
  let offset = 0;

  for (const line of content.split('\n')) {
    const [, marker = '', info = ''] = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(line) ?? [];
    if (!fence) {
      if (line.startsWith('## ')) return offset;
      fence = marker;
    } else if (marker.startsWith(fence) && !info.trim()) {
      fence = '';
    }
    offset += line.length + 1;
  }

  return content.length;
}

function parseHeader(header: string): Pick<ParsedTopicFile, 'title' | 'summary' | 'sources'> {
  let title = '';
  let summary = '';
  const sources: string[] = [];
  let inSources = false;

  for (const line of header.split('\n')) {
    const item = /^\s*-\s+(.+)$/.exec(line);
    if (inSources && item) {
      sources.push(unquote(item[1].trim()));
      continue;
    }

    const colon = line.indexOf(':');
    if (colon === -1) continue;
    const key = line.slice(0, colon).trim();
    const value = unquote(line.slice(colon + 1).trim());
    inSources = key === 'sources';
    if (key === 'title') title = value;
    if (key === 'summary') summary = value;
  }

  return { title, summary, sources };
}

// Only a value wholly inside one pair: `"Save" and "Cancel"` keeps its quotes.
function unquote(value: string): string {
  return value.replace(/^(["'])((?:(?!\1).)*)\1$/, '$2');
}
