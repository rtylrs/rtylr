// Western digits in every language, including Arabic (a product decision:
// they match invoice and task numbers).
export function numberingLocale(lang: string): string {
  return `${lang || 'en'}-u-nu-latn`;
}

type Translate = (key: string, options?: Record<string, unknown>) => string;

function sameDay(a: Date, b: Date): boolean {
  return (
    a.getFullYear() === b.getFullYear() &&
    a.getMonth() === b.getMonth() &&
    a.getDate() === b.getDate()
  );
}

/**
 * "Just now", "5 minutes ago", "Today at 8:00 AM", "Yesterday at 4:30 PM",
 * then a short date. Friendly enough to read at a glance; the exact moment is
 * in {@link exactTime}.
 */
export function friendlyTime(iso: string, lang: string, t: Translate, now = new Date()): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '';
  const locale = numberingLocale(lang);
  const minutes = Math.floor((now.getTime() - date.getTime()) / 60_000);
  if (minutes < 1) return t('notifications.time.justNow');
  if (minutes < 60) {
    return new Intl.RelativeTimeFormat(locale, { numeric: 'always' }).format(-minutes, 'minute');
  }
  const time = date.toLocaleTimeString(locale, { hour: 'numeric', minute: '2-digit' });
  if (sameDay(date, now)) return t('notifications.time.todayAt', { time });
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (sameDay(date, yesterday)) return t('notifications.time.yesterdayAt', { time });
  return date.toLocaleDateString(locale, {
    weekday: 'short',
    day: 'numeric',
    month: 'short',
    ...(date.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }),
  });
}

export function exactTime(iso: string, lang: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleString(numberingLocale(lang), { dateStyle: 'full', timeStyle: 'short' });
}
