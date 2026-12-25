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
  const heading = content.search(/^## /m);
  const split = heading === -1 ? content.length : heading;
  const body = content.slice(0, split).trim();
  if (!body) throw new Error('empty body');

  return { title, summary, sources, body, more: content.slice(split).trim() };
}

function parseHeader(header: string): Pick<ParsedTopicFile, 'title' | 'summary' | 'sources'> {
  let title = '';
  let summary = '';
  const sources: string[] = [];
  let inSources = false;

  for (const line of header.split('\n')) {
    const item = /^\s+-\s+(.+)$/.exec(line);
    if (inSources && item) {
      sources.push(item[1].trim());
      continue;
    }

    const colon = line.indexOf(':');
    if (colon === -1) continue;
    const key = line.slice(0, colon).trim();
    const value = line.slice(colon + 1).trim();
    inSources = key === 'sources';
    if (key === 'title') title = value;
    if (key === 'summary') summary = value;
  }

  return { title, summary, sources };
}
