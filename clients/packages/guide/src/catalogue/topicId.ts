// Characters and length mirror valid_topic_id in services/onion/contexts/portal/src/guide.rs.
// Depth is stricter here: a page, or a page and one child.
const MAX_TOPIC_ID_LENGTH = 120;
const SEGMENT = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

export function topicIdFromPath(relativePath: string): string {
  const segments = relativePath.replace(/\.md$/, '').split('/');
  if (segments[segments.length - 1] === 'index') segments.pop();

  const id = segments.join('.');
  const valid =
    id.length <= MAX_TOPIC_ID_LENGTH &&
    (segments.length === 2 || segments.length === 3) &&
    segments.every((segment) => SEGMENT.test(segment));
  if (!valid) throw new Error(`invalid topic id "${id}" from ${relativePath}`);

  return id;
}

export function moduleOfTopic(id: string): string {
  return id.split('.')[0];
}
