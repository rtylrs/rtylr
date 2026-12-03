import type { TFunction } from 'i18next';

/** "just now", "5m ago", "3h ago", "2d ago", then a short date after 30 days. */
export function formatRelative(dateStr: string, t: TFunction): string {
  const d = new Date(dateStr);
  const diff = Date.now() - d.getTime();
  const mins = Math.floor(diff / 60000);
  if (mins < 1) return t('flow.taskDetail.justNow');
  if (mins < 60) return t('flow.taskDetail.minutesAgo', { count: mins });
  const hours = Math.floor(mins / 60);
  if (hours < 24) return t('flow.taskDetail.hoursAgo', { count: hours });
  const days = Math.floor(hours / 24);
  if (days < 30) return t('flow.taskDetail.daysAgo', { count: days });
  return d.toLocaleDateString(t('flow.taskDetail.dateLocale'), {
    month: 'short',
    day: 'numeric',
  });
}
