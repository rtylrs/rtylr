/**
 * Entries in the order they were made. Versions before this one stored the
 * newest first, so the stored order alone does not say which came first.
 */
export function oldestFirst<T extends { queuedAt: string }>(entries: readonly T[]): T[] {
  const time = (entry: T): number => Date.parse(entry.queuedAt) || 0;
  return [...entries].sort((a, b) => time(a) - time(b));
}
