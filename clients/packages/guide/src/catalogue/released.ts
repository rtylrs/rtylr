export const RELEASED_PAGES: readonly string[] = ['hub.account'];
// Docs can go live before the corresponding markers.
export const PUBLISHED_PAGES: readonly string[] = ['hub.account'];

function pageId(topicId: string): string {
  return topicId.split('.', 2).join('.');
}

export function isPublished(topicId: string): boolean {
  return PUBLISHED_PAGES.includes(pageId(topicId));
}

export function isReleased(topicId: string): boolean {
  return RELEASED_PAGES.includes(pageId(topicId));
}
