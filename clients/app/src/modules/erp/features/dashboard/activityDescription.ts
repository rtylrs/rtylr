import type { TFunction } from 'i18next';

import type { ActivityEntry } from '../../shared/hooks/useActivity';

/** Record types the Operations writers log, each with its own label. */
export const ACTIVITY_SUBJECTS = ['product', 'purchase_order', 'stock_take'] as const;
/** Actions those writers log, each with its own sentence. */
export const ACTIVITY_ACTIONS = [
  'created',
  'updated',
  'deleted',
  'approved',
  'received',
  'status_changed',
] as const;

const isOneOf = <T extends string>(list: readonly T[], value: string): value is T =>
  (list as readonly string[]).includes(value);

/**
 * The line a Recent Activity row shows. Operations writers store no
 * description, only the record type and the action, so the line is built from
 * those in the reader's language. A description a writer did store wins.
 */
export function describeActivity(entry: ActivityEntry, t: TFunction): string {
  const stored = entry.description?.trim();
  if (stored) return stored;
  const entity = entry.entityType ?? '';
  const subject = isOneOf(ACTIVITY_SUBJECTS, entity)
    ? t(`erp.dashboard.activitySubjects.${entity}`)
    : t('erp.dashboard.activitySubjects.record');
  const action = entry.action ?? '';
  return isOneOf(ACTIVITY_ACTIONS, action)
    ? t(`erp.dashboard.activityActions.${action}`, { subject })
    : t('erp.dashboard.activityActions.changed', { subject });
}
