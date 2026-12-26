export type RegisterDatePreset = '7d' | '30d' | 'month';

function formatDeviceISODate(now: Date): string {
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, '0');
  const d = String(now.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

/**
 * Returns the YYYY-MM-DD calendar date of `now` in the business's IANA
 * reporting time zone, falling back to the device zone only when no valid
 * time zone has been resolved yet.
 */
export function todayInTimeZone(timeZone: string, now: Date = new Date()): string {
  const tz = timeZone.trim();
  if (!tz) {
    return formatDeviceISODate(now);
  }
  try {
    const parts = new Intl.DateTimeFormat('en-US', {
      timeZone: tz,
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    }).formatToParts(now);
    const year = parts.find((p) => p.type === 'year')?.value;
    const month = parts.find((p) => p.type === 'month')?.value;
    const day = parts.find((p) => p.type === 'day')?.value;
    if (year && month && day) {
      return `${year}-${month}-${day}`;
    }
  } catch {
    // Fall back safely when an unexpected timezone identifier is received.
  }
  return formatDeviceISODate(now);
}

/** Subtracts calendar days from a YYYY-MM-DD date using pure UTC calendar math. */
function subtractCalendarDays(isoDate: string, days: number): string {
  const [y, m, d] = isoDate.split('-').map(Number);
  const utc = new Date(Date.UTC(y, m - 1, d - days));
  const yy = utc.getUTCFullYear();
  const mm = String(utc.getUTCMonth() + 1).padStart(2, '0');
  const dd = String(utc.getUTCDate()).padStart(2, '0');
  return `${yy}-${mm}-${dd}`;
}

/** Find the first instant of a reporting day, including days that skip midnight. */
export function reportingDayStart(day: string, timeZone: string): string {
  const midnight = Date.parse(`${day}T00:00:00Z`);
  const formatter = new Intl.DateTimeFormat('sv-SE', {
    timeZone,
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
  });
  let lo = midnight - 86400000;
  let hi = midnight + 86400000;
  while (lo < hi) {
    const mid = Math.floor((lo + hi) / 2);
    if (formatter.format(mid) < day) lo = mid + 1;
    else hi = mid;
  }
  return new Date(lo).toISOString();
}

export function historyRange(from: string, to: string, timezone: string) {
  return {
    from: reportingDayStart(from, timezone),
    to: reportingDayStart(subtractCalendarDays(to, -1), timezone),
  };
}

/** Computes a preset date range anchored to "today" in the business time zone. */
export function presetRangeInTimeZone(
  preset: RegisterDatePreset,
  timeZone: string,
  now: Date = new Date()
): { from: string; to: string } {
  const end = todayInTimeZone(timeZone, now);
  if (preset === '7d') {
    return { from: subtractCalendarDays(end, 6), to: end };
  }
  if (preset === '30d') {
    return { from: subtractCalendarDays(end, 29), to: end };
  }
  const [y, m] = end.split('-');
  return { from: `${y}-${m}-01`, to: end };
}
