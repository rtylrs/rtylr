import { describe, expect, it } from 'vitest';
import { buildCatalogue, docsPages } from './catalogue';

const SOURCE = 'clients/app/src/a.tsx';
const ID = 'hub.account';

const topic = (title: string, summary = 'What it does.', sources: string[] = []): string =>
  [
    '---',
    `title: ${title}`,
    `summary: ${summary}`,
    ...(sources.length ? ['sources:', ...sources.map((source) => `  - ${source}`)] : []),
    '---',
    `${title} body.`,
    '',
    '## More',
    `${title} more.`,
  ].join('\n');

const files = (path = 'hub/account/index.md'): Record<string, string> => ({
  [`en/${path}`]: topic('English', 'What it does.', [SOURCE]),
  [`fr/${path}`]: topic('French', 'What it does.', ['ignored.tsx']),
  [`ar/${path}`]: topic('Arabic'),
});

const build = (input: Record<string, string>, used: string[] = [ID]) =>
  buildCatalogue(input, new Set(used), (path) => path === SOURCE);

describe('buildCatalogue', () => {
  it('builds one topic from three language files with sources taken from English', () => {
    const text = (title: string) => ({
      title,
      summary: 'What it does.',
      body: `${title} body.`,
      more: `## More\n${title} more.`,
    });

    expect(build(files())).toEqual({
      topics: [
        {
          id: ID,
          module: 'hub',
          sources: [SOURCE],
          sections: [],
          text: { en: text('English'), fr: text('French'), ar: text('Arabic') },
        },
      ],
      errors: [],
      warnings: [],
    });
  });

  it('reports a topic missing in ar, naming the topic id and the language', () => {
    const input = files();
    delete input['ar/hub/account/index.md'];

    expect(build(input)).toMatchObject({ topics: [], errors: ['hub.account: missing in ar'] });
  });

  it('names the file whose first heading skips a level', () => {
    const path = 'fr/hub/account/index.md';
    const input = { ...files(), [path]: `${topic('French').split('\n## ')[0]}\n### Tips` };

    expect(build(input).errors).toContain(`${path}: the first heading must start with "## "`);
  });

  it('reports a summary of 141 characters and accepts 140', () => {
    const withSummary = (length: number) => ({
      ...files(),
      'ar/hub/account/index.md': topic('Arabic', 'ع'.repeat(length)),
    });

    expect(build(withSummary(140)).errors).toEqual([]);
    expect(build(withSummary(141)).errors).toEqual([
      'ar/hub/account/index.md: summary is 141 characters, the limit is 140',
    ]);
  });

  it('reports an English file without sources', () => {
    const input = { ...files(), 'en/hub/account/index.md': topic('English') };

    expect(build(input).errors).toEqual(['en/hub/account/index.md: no sources']);
  });

  it('reports a source path that does not exist', () => {
    const input = {
      ...files(),
      'en/hub/account/index.md': topic('English', 'S.', [SOURCE, 'gone.tsx']),
    };

    expect(build(input).errors).toEqual([
      'en/hub/account/index.md: source "gone.tsx" does not exist',
    ]);
  });

  it('reports a malformed file with its path and the parse reason', () => {
    const input = { ...files(), 'fr/hub/account/index.md': 'No front matter.' };

    expect(build(input)).toMatchObject({
      topics: [],
      errors: ['fr/hub/account/index.md: missing front matter'],
    });
  });

  it('warns, without an error, on a topic no code uses', () => {
    const result = build(files(), []);

    expect(result.errors).toEqual([]);
    expect(result.warnings).toEqual(['hub.account: no code refers to this topic']);
    expect(result.topics).toHaveLength(1);
  });

  it('returns every error in one pass, not just the first', () => {
    const input: Record<string, string> = {
      ...files(),
      'en/hub/account.md': topic('Twin', 'S.', [SOURCE]),
      'de/hub/account.md': topic('German'),
      'en/hub/Bad.md': topic('Bad'),
      'fr/hub/account/index.md': 'No front matter.',
    };
    delete input['ar/hub/account/index.md'];

    expect(build(input).errors).toEqual([
      'de/hub/account.md: unknown language folder "de"',
      'en/hub/Bad.md: invalid topic id "hub.Bad" from hub/Bad.md',
      'en/hub/account/index.md: topic hub.account is already defined by en/hub/account.md',
      'fr/hub/account/index.md: missing front matter',
      'hub.account: missing in ar',
    ]);
  });
});

const page = (sections: string[]): Record<string, string> => ({
  ...files(),
  'en/hub/account/index.md': topic('English', 'What it does.', [SOURCE]).replace(
    'sources:',
    ['sections:', ...sections.map((section) => `  - ${section}`), 'sources:'].join('\n')
  ),
});

const withChildren = (sections: string[], children: string[]): Record<string, string> =>
  children.reduce(
    (input, child) => ({ ...input, ...files(`hub/account/${child}.md`) }),
    page(sections)
  );

const buildAll = (input: Record<string, string>) =>
  build(input, [ID, `${ID}.avatar`, `${ID}.phone`]);

describe('page sections', () => {
  it('reports a child topic whose page topic does not exist', () => {
    const result = buildAll(files('hub/account/phone.md'));

    expect(result.errors).toEqual(['hub.account.phone: no page topic hub.account']);
  });

  it('reports a child the page does not list', () => {
    const result = buildAll(withChildren(['avatar'], ['avatar', 'phone']));

    expect(result.errors).toEqual(['hub.account: sections does not list phone']);
  });

  it('reports a section listed more than once, one time per name', () => {
    const result = buildAll(withChildren(['phone', 'phone', 'phone'], ['phone']));

    expect(result.errors).toEqual(['hub.account: sections lists phone twice']);
  });

  it('reports a listed section with no topic', () => {
    const result = buildAll(withChildren(['avatar', 'fax'], ['avatar']));

    expect(result.errors).toEqual(['hub.account: sections lists unknown topic fax']);
  });
});

describe('docsPages', () => {
  it('returns each page with its sections in the listed order, not alphabetical', () => {
    const { topics, errors } = buildAll(withChildren(['phone', 'avatar'], ['avatar', 'phone']));
    const [account, avatar, phone] = topics;

    expect(errors).toEqual([]);
    expect(docsPages(topics)).toEqual([
      {
        id: ID,
        module: 'hub',
        text: account.text,
        sections: [
          { anchor: 'phone', text: phone.text },
          { anchor: 'avatar', text: avatar.text },
        ],
      },
    ]);
  });
});
