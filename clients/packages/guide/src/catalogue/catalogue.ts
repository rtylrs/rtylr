import { parseTopicFile, type ParsedTopicFile } from './frontmatter.ts';
import { moduleOfTopic, topicIdFromPath } from './topicId.ts';

export const GUIDE_LANGUAGES = ['en', 'fr', 'ar'] as const;
export type GuideLanguage = (typeof GUIDE_LANGUAGES)[number];
export const SUMMARY_MAX = 140;

export interface CatalogueTopic {
  id: string;
  module: string;
  sources: string[];
  text: Record<GuideLanguage, { title: string; summary: string; body: string; more: string }>;
}
export interface CatalogueResult {
  topics: CatalogueTopic[];
  errors: string[];
  warnings: string[];
}

interface TopicFile {
  path: string;
  parsed?: ParsedTopicFile; // absent when the file does not parse
}

type TopicFiles = Partial<Record<GuideLanguage, TopicFile>>;

const isLanguage = (value: string): value is GuideLanguage =>
  GUIDE_LANGUAGES.some((language) => language === value);

const reason = (error: unknown): string => (error instanceof Error ? error.message : String(error));

/** files: path relative to content/, e.g. "en/hub/account/index.md" -> file text.
 *  usedIds: topic ids found in app source. sourceExists: does a repo path exist. */
export function buildCatalogue(
  files: Record<string, string>,
  usedIds: ReadonlySet<string>,
  sourceExists: (path: string) => boolean
): CatalogueResult {
  const errors: string[] = [];
  const warnings: string[] = [];
  const found = new Map<string, TopicFiles>();

  for (const path of Object.keys(files).sort()) {
    const [language, ...rest] = path.split('/');
    if (!isLanguage(language)) {
      errors.push(`${path}: unknown language folder "${language}"`);
      continue;
    }

    let id: string;
    try {
      id = topicIdFromPath(rest.join('/'));
    } catch (error) {
      errors.push(`${path}: ${reason(error)}`);
      continue;
    }

    const topic: TopicFiles = found.get(id) ?? {};
    found.set(id, topic);
    const twin = topic[language];
    if (twin) {
      errors.push(`${path}: topic ${id} is already defined by ${twin.path}`);
      continue;
    }
    const file: TopicFile = { path };
    topic[language] = file;

    try {
      file.parsed = parseTopicFile(files[path]);
    } catch (error) {
      errors.push(`${path}: ${reason(error)}`);
      continue;
    }

    const length = [...file.parsed.summary].length;
    if (length > SUMMARY_MAX) {
      errors.push(`${path}: summary is ${length} characters, the limit is ${SUMMARY_MAX}`);
    }
    if (language !== 'en') continue;
    if (!file.parsed.sources.length) errors.push(`${path}: no sources`);
    for (const source of file.parsed.sources) {
      if (!sourceExists(source)) errors.push(`${path}: source "${source}" does not exist`);
    }
  }

  const topics: CatalogueTopic[] = [];
  for (const id of [...found.keys()].sort()) {
    const topic = found.get(id) ?? {};
    for (const language of GUIDE_LANGUAGES) {
      if (!topic[language]) errors.push(`${id}: missing in ${language}`);
    }
    if (!usedIds.has(id)) warnings.push(`${id}: no code refers to this topic`);

    const en = topic.en?.parsed;
    const fr = topic.fr?.parsed;
    const ar = topic.ar?.parsed;
    if (!en || !fr || !ar) continue;
    topics.push({
      id,
      module: moduleOfTopic(id),
      sources: en.sources,
      text: { en: textOf(en), fr: textOf(fr), ar: textOf(ar) },
    });
  }

  return { topics, errors, warnings };
}

function textOf({ title, summary, body, more }: ParsedTopicFile) {
  return { title, summary, body, more };
}
