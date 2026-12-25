export const LIST_GROUP_KEYS = ['status', 'assignee', 'priority', 'due', 'epic', 'none'] as const;

export type ListGroupKey = (typeof LIST_GROUP_KEYS)[number];

const isGroupKey = (value: unknown): value is ListGroupKey =>
  (LIST_GROUP_KEYS as readonly unknown[]).includes(value);

/** The grouping from whatever was stored. Anything unknown means by status. */
export function parseListGroupBy(raw: unknown): { groupBy: ListGroupKey } {
  const value =
    raw !== null && typeof raw === 'object' && 'groupBy' in raw ? raw.groupBy : undefined;
  return { groupBy: isGroupKey(value) ? value : 'status' };
}
