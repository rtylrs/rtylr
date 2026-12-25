import { parseTopicFile, type ParsedTopicFile } from './frontmatter.ts';
import { moduleOfTopic, topicIdFromPath } from './topicId.ts';

export const GUIDE_LANGUAGES = ['en', 'fr', 'ar'] as const;
export type GuideLanguage = (typeof GUIDE_LANGUAGES)[number];
export const SUMMARY_MAX = 140;

export interface GuideDocsTopic {
  title: string;
  summary: string;
  body: string;
  more: string;
}
export interface GuideDocsPage {
  id: string; // 'hub.account'
  module: string; // 'hub'
  text: Record<GuideLanguage, GuideDocsTopic>;
  sections: { anchor: string; text: Record<GuideLanguage, GuideDocsTopic> }[];
}
export interface CatalogueTopic {
  id: string;
  module: string;
  sources: string[];
  sections: string[]; // child topic names, from the English page file
  text: Record<GuideLanguage, GuideDocsTopic>;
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

  errors.push(...sectionErrors(found));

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
      sections: en.sections,
      text: { en: textOf(en), fr: textOf(fr), ar: textOf(ar) },
    });
  }

  return { topics, errors, warnings };
}

const isPageId = (id: string): boolean => id.split('.').length === 2;

// Every child topic has a page, and each page lists exactly its children.
function sectionErrors(found: ReadonlyMap<string, TopicFiles>): string[] {
  const errors: string[] = [];
  const ids = [...found.keys()].sort();

  for (const id of ids) {
    if (!isPageId(id)) {
      const pageId = id.slice(0, id.lastIndexOf('.'));
      if (!found.has(pageId)) errors.push(`${id}: no page topic ${pageId}`);
      continue;
    }

    const listed = found.get(id)?.en?.parsed?.sections;
    if (!listed) continue;
    for (const childId of ids.filter((other) => other.startsWith(`${id}.`))) {
      const name = childId.slice(id.length + 1);
      if (!listed.includes(name)) errors.push(`${id}: sections does not list ${name}`);
    }
    const repeated = new Set(listed.filter((name, index) => listed.indexOf(name) !== index));
    for (const name of repeated) errors.push(`${id}: sections lists ${name} twice`);
    for (const name of listed) {
      if (!found.has(`${id}.${name}`)) {
        errors.push(`${id}: sections lists unknown topic ${name}`);
      }
    }
  }

  return errors;
}

/** One entry per page topic, its sections in the order the page lists them. */
export function docsPages(topics: CatalogueTopic[]): GuideDocsPage[] {
  const byId = new Map(topics.map((topic) => [topic.id, topic]));

  return topics
    .filter((topic) => isPageId(topic.id))
    .map(({ id, module, text, sections }) => ({
      id,
      module,
      text,
      sections: sections.map((anchor) => {
        const child = byId.get(`${id}.${anchor}`);
        if (!child) throw new Error(`${id}: no topic for section ${anchor}`);
        return { anchor, text: child.text };
      }),
    }));
}

function textOf({ title, summary, body, more }: ParsedTopicFile): GuideDocsTopic {
  return { title, summary, body, more };
}
