import { beforeAll, describe, it, expect } from 'vitest';
import i18next, { type TFunction } from 'i18next';
import {
  addTaskLine,
  buildChangelog,
  changelogFileName,
  changelogLength,
  clientTitle,
  escapeMarkdown,
  removeTaskLine,
} from './changelog';
import type { ProjectRelease } from '../useReleases';
import { initTestI18n } from '../../../shared/testing/i18n';

let t: TFunction;
beforeAll(async () => {
  await initTestI18n();
  t = i18next.getFixedT('en');
});

const release: ProjectRelease = {
  id: '5',
  version: 'v1.4',
  releasedAt: '2026-11-28T10:00:00Z',
  tasks: [
    {
      id: '7',
      identifier: 'T-7',
      title: '[Flow > Plan > Cycles] cycles can be opened',
      taskType: 'feature',
      pullRequests: [{ ref: 'acme/web#7', url: 'https://github.com/acme/web/pull/7' }],
    },
    {
      id: '8',
      identifier: 'T-8',
      title: 'Login fails on Safari',
      taskType: 'bug',
      pullRequests: [],
    },
    {
      id: '9',
      identifier: 'T-9',
      title: 'Rotate *signing* keys',
      taskType: 'chore',
      internalOnly: true,
    },
  ],
};

const tasks = release.tasks!;

describe('buildChangelog (T-382)', () => {
  it('writes the internal version grouped New, Improved, Fixed with keys and PR links', () => {
    expect(buildChangelog(release, 'internal', t, 'en-US')).toBe(
      [
        '## v1.4 · November 28, 2026',
        '',
        '### New',
        '- T-7 \\[Flow \\> Plan \\> Cycles\\] cycles can be opened ([acme/web\\#7](<https://github.com/acme/web/pull/7>))',
        '',
        '### Improved',
        '- T-9 Rotate \\*signing\\* keys',
        '',
        '### Fixed',
        '- T-8 Login fails on Safari',
        '',
      ].join('\n')
    );
  });

  it('writes the client version in plain words, without keys, links or internal tasks', () => {
    expect(buildChangelog(release, 'client', t, 'en-US')).toBe(
      [
        '## v1.4 · November 28, 2026',
        '',
        '### New',
        '- Cycles can be opened',
        '',
        '### Fixed',
        '- Login fails on Safari',
        '',
      ].join('\n')
    );
  });

  it('dates an Arabic changelog in Arabic', () => {
    expect(buildChangelog(release, 'client', t, 'ar').split('\n')[0]).toContain('نوفمبر');
  });

  it('says there is nothing to list when every task is internal', () => {
    const onlyInternal = { ...release, tasks: [tasks[2]] };
    expect(buildChangelog(onlyInternal, 'client', t, 'en-US')).toContain('No changes to list.');
  });

  it('escapes the version a user typed', () => {
    const heading = buildChangelog(
      { ...release, version: '<img src=x onerror=alert(1)>' },
      'client',
      t,
      'en-US'
    ).split('\n')[0];
    expect(heading).toBe('## \\<img src=x onerror=alert(1)\\> · November 28, 2026');
  });

  it('wraps pull request URLs as link destinations', () => {
    const odd = {
      ...release,
      tasks: [{ ...tasks[1], pullRequests: [{ ref: 'a/b#1', url: 'https://x.test/a b>(c)' }] }],
    };
    expect(buildChangelog(odd, 'internal', t, 'en-US')).toContain(
      '([a/b\\#1](<https://x.test/a b%3E(c)>))'
    );
  });

  it('keeps a title that is only a location prefix and names the file safely', () => {
    expect(clientTitle('[Billing]')).toBe('[Billing]');
    expect(changelogFileName('v1.4 / beta', 'client')).toBe('changelog-v1.4-beta-client.md');
  });
});

describe('escapeMarkdown (T-382)', () => {
  it.each([
    ['HTML', '<b>bold</b>', '\\<b\\>bold\\</b\\>'],
    ['emphasis and code', '*a* _b_ `c`', '\\*a\\* \\_b\\_ \\`c\\`'],
    ['strikethrough', '~~gone~~', '\\~\\~gone\\~\\~'],
    ['links and images', '![x](y) [z](w)', '\\!\\[x\\](y) \\[z\\](w)'],
    ['a table cell', 'a | b', 'a \\| b'],
    ['a heading', '# Title', '\\# Title'],
    ['a quote', '> quoted', '\\> quoted'],
    ['a dash list', '- item', '\\- item'],
    ['a plus list', '+ item', '\\+ item'],
    ['an ordered list', '1. item', '1\\. item'],
    ['an ordered list with a parenthesis', '2) item', '2\\) item'],
    ['a thematic break', '---', '\\---'],
    ['an entity', '&lt;', '\\&lt;'],
    ['a bare URL', 'see https://evil.test', 'see https\\://evil.test'],
    ['a www link', 'www.evil.test', 'www\\.evil.test'],
    ['a line break', 'one\n# two', 'one \\# two'],
    ['a backslash', 'a\\b', 'a\\\\b'],
  ])('neutralises %s', (_name, input, expected) => {
    expect(escapeMarkdown(input)).toBe(expected);
  });

  it('leaves plain words, including Arabic, alone', () => {
    expect(escapeMarkdown('Faster search in 2026')).toBe('Faster search in 2026');
    expect(escapeMarkdown('بحث أسرع')).toBe('بحث أسرع');
  });
});

describe('removeTaskLine and addTaskLine (T-382)', () => {
  const visible = { ...release, tasks: tasks.map((task) => ({ ...task, internalOnly: false })) };
  let generated = '';
  beforeAll(() => {
    generated = buildChangelog(visible, 'client', t, 'en-US');
  });

  it('takes out only that task, keeping edits elsewhere, and drops an emptied section', () => {
    const edited = generated.replace('- Login fails on Safari', '- Login works on Safari again');
    const out = removeTaskLine(edited, tasks[2], t);
    expect(out).not.toContain('Rotate');
    expect(out).not.toContain('### Improved');
    expect(out).toContain('- Login works on Safari again');
    expect(out).toContain('### New\n- Cycles can be opened\n\n### Fixed');
  });

  it('puts a task back in its section, or in a new one at the end', () => {
    const withoutRotate = removeTaskLine(generated, tasks[2], t);
    const back = addTaskLine(withoutRotate, tasks[2], t);
    expect(back).toContain('### Improved\n- Rotate \\*signing\\* keys');
    const secondBug = { ...tasks[1], id: '10', title: 'Logout hangs' };
    expect(addTaskLine(generated, secondBug, t)).toContain(
      '### Fixed\n- Login fails on Safari\n- Logout hangs\n'
    );
  });

  it('replaces "No changes to list." and leaves text without the line unchanged', () => {
    const empty = buildChangelog({ ...release, tasks: [] }, 'client', t, 'en-US');
    const added = addTaskLine(empty, tasks[1], t);
    expect(added).not.toContain('No changes to list.');
    expect(added).toContain('### Fixed\n- Login fails on Safari');
    expect(removeTaskLine('My own words', tasks[1], t)).toBe('My own words');
  });

  it('counts characters as the server does', () => {
    expect(changelogLength('ب'.repeat(20000))).toBe(20000);
    expect(changelogLength('🚀')).toBe(1);
  });
});
