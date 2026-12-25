import { GUIDE_LANGUAGES, type CatalogueTopic } from './catalogue.ts';
import { topicIdFromPath } from './topicId.ts';

const CONTENT_DIR = 'clients/packages/guide/content/';

/** The topic a repo path holds the content of, if it is a content file. */
function topicOfContentFile(path: string): string | undefined {
  if (!path.startsWith(CONTENT_DIR) || !path.endsWith('.md')) return undefined;
  const [language, ...rest] = path.slice(CONTENT_DIR.length).split('/');
  if (!GUIDE_LANGUAGES.some((known) => known === language)) return undefined;
  try {
    return topicIdFromPath(rest.join('/'));
  } catch {
    return undefined; // not a topic file; the guide build reports bad names
  }
}

/** Topics with a changed source and no change to their own content.
 *  changedFiles: paths relative to the repo root. */
export function topicsToRecheck(
  topics: CatalogueTopic[],
  changedFiles: string[]
): { id: string; sources: string[] }[] {
  const changed = new Set(changedFiles);
  const edited = new Set(changedFiles.map(topicOfContentFile));

  return topics
    .filter((topic) => !edited.has(topic.id))
    .map(({ id, sources }) => ({ id, sources: sources.filter((source) => changed.has(source)) }))
    .filter((topic) => topic.sources.length);
}
