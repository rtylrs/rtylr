import type { TFunction } from 'i18next';
import type { ProjectRelease } from '../useReleases';

export type ChangelogAudience = 'internal' | 'client';
export type ChangelogLanguage = 'en' | 'ar';

/** The languages a changelog is written in, as the API allows. */
export const CHANGELOG_LANGUAGES: readonly ChangelogLanguage[] = ['en', 'ar'];

/** The most characters a saved changelog version may hold, as the API allows. */
export const MAX_CHANGELOG_LENGTH = 20000;

export function isChangelogAudience(value: string): value is ChangelogAudience {
  return value === 'internal' || value === 'client';
}

export function isChangelogLanguage(value: string | undefined): value is ChangelogLanguage {
  return value === 'en' || value === 'ar';
}

/** Characters as the server counts them (code points, not UTF-16 units). */
export function changelogLength(text: string): number {
  return [...text].length;
}

type ReleaseTask = NonNullable<ProjectRelease['tasks']>[number];

// Sections in the order a reader wants them. A feature is new, a bug is a
// fix, and the rest (tasks, chores, spikes, epics) improve what is there.
const SECTIONS = ['new', 'improved', 'fixed'] as const;
type Section = (typeof SECTIONS)[number];

function sectionOf(taskType: string | undefined): Section {
  if (taskType === 'feature') return 'new';
  if (taskType === 'bug') return 'fixed';
  return 'improved';
}

/**
 * A title as a client reads it: without the "[Flow > Plan > Cycles]" location
 * prefixes the team writes for itself, and starting with a capital.
 */
export function clientTitle(title: string): string {
  const plain = title.replace(/^(\s*\[[^\]]*\]\s*)+/, '').trim() || title.trim();
  return plain.charAt(0).toLocaleUpperCase() + plain.slice(1);
}

/**
 * Makes text read literally in Markdown (CommonMark and GFM), so a task title
 * or a version can't become a link, an image, HTML, emphasis, strikethrough,
 * a table cell, a heading, a quote or a nested list once the changelog is
 * pasted somewhere that renders it.
 */
export function escapeMarkdown(text: string): string {
  return (
    text
      // One line: a line break inside a list item could start a new block.
      .replace(/\s*[\r\n]+\s*/g, ' ')
      .replace(/([\\`*_[\]<>~|#!&])/g, '\\$1')
      // Bare URLs that GFM would link on its own.
      .replace(/\b(https?):\/\//gi, '$1\\://')
      .replace(/\bwww\./gi, 'www\\.')
      // Markers that only count at the start of a block: a nested list
      // ("- ", "+ ", "1. ", "1) ") or a thematic break ("---").
      .replace(/^([+-])/, '\\$1')
      .replace(/^(\d+)([.)])/, '$1\\$2')
  );
}

// A link destination in angle brackets takes any URL; only "<", ">" and line
// breaks would end it early.
function linkDestination(url: string): string {
  return `<${url.replace(/[<>\r\n]/g, encodeURIComponent)}>`;
}

/** One task as its changelog line reads, without the list marker. */
export function taskLine(task: ReleaseTask, audience: ChangelogAudience): string {
  if (audience === 'client') return escapeMarkdown(clientTitle(task.title ?? ''));
  const prs = (task.pullRequests ?? [])
    .map((pr) =>
      pr.url
        ? `[${escapeMarkdown(pr.ref ?? '')}](${linkDestination(pr.url)})`
        : escapeMarkdown(pr.ref ?? '')
    )
    .join(', ');
  return `${escapeMarkdown(task.identifier ?? '')} ${escapeMarkdown(task.title ?? '')}${prs ? ` (${prs})` : ''}`;
}

function sectionHeading(section: Section, t: TFunction): string {
  return `### ${t(`flow.changelog.section.${section}`)}`;
}

/**
 * Writes a release's changelog as Markdown (T-382), grouped as New, Improved
 * and Fixed by task type. The internal version keeps task keys and pull
 * request links; the client version drops them, and the tasks marked
 * internal only. `t` and `locale` are the changelog's language, which can
 * differ from the screen's.
 */
export function buildChangelog(
  release: ProjectRelease,
  audience: ChangelogAudience,
  t: TFunction,
  locale: string
): string {
  const tasks = (release.tasks ?? []).filter(
    (task) => audience === 'internal' || !task.internalOnly
  );
  const date = release.releasedAt
    ? new Date(release.releasedAt).toLocaleDateString(locale, {
        year: 'numeric',
        month: 'long',
        day: 'numeric',
      })
    : '';
  const lines = [`## ${escapeMarkdown(release.version ?? '')}${date ? ` · ${date}` : ''}`];
  for (const section of SECTIONS) {
    const inSection = tasks.filter((task) => sectionOf(task.taskType) === section);
    if (inSection.length === 0) continue;
    lines.push('', sectionHeading(section, t));
    for (const task of inSection) lines.push(`- ${taskLine(task, audience)}`);
  }
  if (tasks.length === 0) lines.push('', t('flow.changelog.nothing'));
  return lines.join('\n') + '\n';
}

/**
 * Takes one task's line out of a client changelog, leaving every other line
 * as the user wrote it. A section left empty loses its heading. Text without
 * the line comes back unchanged.
 */
export function removeTaskLine(markdown: string, task: ReleaseTask, t: TFunction): string {
  const lines = markdown.split('\n');
  const at = lines.indexOf(`- ${taskLine(task, 'client')}`);
  if (at < 0) return markdown;
  lines.splice(at, 1);
  const heading = lines.lastIndexOf(sectionHeading(sectionOf(task.taskType), t), at - 1);
  const next = lines[heading + 1];
  if (heading >= 0 && (next === undefined || !next.startsWith('- '))) {
    // The heading and the blank line before it.
    lines.splice(
      heading > 0 && lines[heading - 1] === '' ? heading - 1 : heading,
      heading > 0 ? 2 : 1
    );
  }
  return lines.join('\n');
}

/**
 * Puts one task's line back in a client changelog: at the end of its section,
 * or in a new section at the end when the user removed that one. Every other
 * line stays as the user wrote it.
 */
export function addTaskLine(markdown: string, task: ReleaseTask, t: TFunction): string {
  const entry = `- ${taskLine(task, 'client')}`;
  const lines = markdown.replace(/\n+$/, '').split('\n');
  if (lines.includes(entry)) return markdown;
  const nothing = lines.indexOf(t('flow.changelog.nothing'));
  if (nothing >= 0) lines.splice(nothing, 1);
  const heading = sectionHeading(sectionOf(task.taskType), t);
  const at = lines.indexOf(heading);
  if (at < 0) {
    while (lines.length > 0 && lines[lines.length - 1] === '') lines.pop();
    lines.push('', heading, entry);
  } else {
    let end = at + 1;
    while (end < lines.length && lines[end].startsWith('- ')) end++;
    lines.splice(end, 0, entry);
  }
  return lines.join('\n') + '\n';
}

/** A file name for a release's changelog, e.g. changelog-v1.4-client.md. */
export function changelogFileName(
  version: string | undefined,
  audience: ChangelogAudience
): string {
  const safe = (version ?? 'release').replace(/[^\w.-]+/g, '-');
  return `changelog-${safe}-${audience}.md`;
}
