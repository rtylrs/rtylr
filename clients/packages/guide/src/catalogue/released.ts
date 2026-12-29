export const RELEASED_PAGES: readonly string[] = ['hub.account'];
// Docs can go live before the corresponding markers.
export const PUBLISHED_PAGES: readonly string[] = ['hub.account'];

export function isReleased(topicId: string): boolean {
  return RELEASED_PAGES.includes(topicId.split('.', 2).join('.'));
}
