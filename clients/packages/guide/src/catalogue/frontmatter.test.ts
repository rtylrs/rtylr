import { describe, expect, it } from 'vitest';
import { parseTopicFile } from './frontmatter';

const file = (header: string[], body: string): string => ['---', ...header, '---', body].join('\n');

const header = ['title: Full name', 'summary: The name teammates see across rtylr.'];

describe('parseTopicFile', () => {
  it('reads title, summary, sources and splits body at the first second-level heading', () => {
    const text = file(
      [...header, 'sources:', '  - clients/app/src/a.tsx', '  - clients/app/src/b.tsx'],
      'Body Markdown.\n\nStill body.\n\n## More detail\nOnly on the docs page.\n\n## Even more\nLast.\n'
    );

    expect(parseTopicFile(text)).toEqual({
      title: 'Full name',
      summary: 'The name teammates see across rtylr.',
      sources: ['clients/app/src/a.tsx', 'clients/app/src/b.tsx'],
      sections: [],
      body: 'Body Markdown.\n\nStill body.',
      more: '## More detail\nOnly on the docs page.\n\n## Even more\nLast.',
    });
  });

  it('returns empty more when there is no second-level heading', () => {
    expect(parseTopicFile(file(header, 'Body only.')).more).toBe('');
  });

  it('returns empty sources when the key is absent', () => {
    expect(parseTopicFile(file(header, 'Body.')).sources).toEqual([]);
  });

  it('reads sections as their own list, and [] when the key is absent', () => {
    const text = file(
      [...header, 'sections:', '  - avatar', '  - profile', 'sources:', '  - a.tsx'],
      'Body.'
    );

    expect(parseTopicFile(text)).toMatchObject({
      sections: ['avatar', 'profile'],
      sources: ['a.tsx'],
    });
    expect(parseTopicFile(file(header, 'Body.')).sections).toEqual([]);
  });

  it('throws "missing front matter" when the file does not start with ---', () => {
    expect(() => parseTopicFile('title: Full name\n\nBody.')).toThrow('missing front matter');
    expect(() => parseTopicFile('---\ntitle: Full name\nBody.')).toThrow('missing front matter');
  });

  it('throws "missing title" and "missing summary" when either is empty', () => {
    expect(() => parseTopicFile(file(['title:', 'summary: S.'], 'Body.'))).toThrow('missing title');
    expect(() => parseTopicFile(file(['title: T', 'summary:   '], 'Body.'))).toThrow(
      'missing summary'
    );
  });

  it('throws "empty body" when nothing precedes the first second-level heading', () => {
    expect(() => parseTopicFile(file(header, '\n## More detail\nText.'))).toThrow('empty body');
  });

  it('rejects text whose first heading is not a second-level one', () => {
    const message = 'the first heading must start with "## "';
    for (const heading of ['### Tips', '#### Tips', '# Tips', '  ### Tips', '###']) {
      expect(() => parseTopicFile(file(header, `Body.\n\n${heading}\n\n## More`))).toThrow(message);
    }
    expect(() => parseTopicFile(file(header, 'Body.\n\n## More\n\n### Tips'))).not.toThrow();
    expect(() => parseTopicFile(file(header, '```\n### Code\n```\n\n#1 of 3'))).not.toThrow();
  });

  it('keeps a colon inside a value', () => {
    const text = file(['title: Rate', 'summary: Rate: how much per hour.'], 'Body.');

    expect(parseTopicFile(text).summary).toBe('Rate: how much per hour.');
  });

  it('ignores header lines without a colon', () => {
    const text = file(
      ['titles', 'summary: S.', 'sources:', '  - a.tsx', '', '  - b.tsx', 'title: T'],
      'Body.'
    );

    expect(parseTopicFile(text)).toMatchObject({ title: 'T', sources: ['a.tsx', 'b.tsx'] });
    expect(() => parseTopicFile(file(['titles', 'summary: S.'], 'Body.'))).toThrow('missing title');
  });

  it('accepts Windows line endings', () => {
    const text = file(
      [...header, 'sources:', '  - clients/app/src/a.tsx'],
      'Body.\n\n## More\nText.'
    ).replace(/\n/g, '\r\n');

    expect(parseTopicFile(text)).toMatchObject({
      title: 'Full name',
      sources: ['clients/app/src/a.tsx'],
      body: 'Body.',
      more: '## More\nText.',
    });
  });

  it('does not split at a "## " line inside a fenced code block', () => {
    const backticks = '```md\n## Not a heading\n```';
    const tildes = '~~~~\n~~~\n## Still code\n~~~~';
    const text = file(header, `${backticks}\n\n${tildes}\n\n## More detail\nText.`);

    expect(parseTopicFile(text)).toMatchObject({
      body: `${backticks}\n\n${tildes}`,
      more: '## More detail\nText.',
    });
  });

  it('accepts a sources item written at column 0', () => {
    const text = file([...header, 'sources:', '- a.tsx', '  - b.tsx'], 'Body.');

    expect(parseTopicFile(text).sources).toEqual(['a.tsx', 'b.tsx']);
  });

  it('removes matching quotes around a value', () => {
    const text = file(
      ['title: "Full name"', "summary: 'Seen by teammates.'", 'sources:', '  - "a.tsx"'],
      'Body.'
    );

    expect(parseTopicFile(text)).toMatchObject({
      title: 'Full name',
      summary: 'Seen by teammates.',
      sources: ['a.tsx'],
    });
    expect(
      parseTopicFile(file(['title: The "Pro" plan', 'summary: "Open'], 'Body.'))
    ).toMatchObject({ title: 'The "Pro" plan', summary: '"Open' });
  });

  it('keeps the quotes of a value that only starts and ends with a quoted word', () => {
    const text = file(['title: "Save" and "Cancel"', "summary: 'Yes' or 'No'"], 'Body.');

    expect(parseTopicFile(text)).toMatchObject({
      title: '"Save" and "Cancel"',
      summary: "'Yes' or 'No'",
    });
  });
});
