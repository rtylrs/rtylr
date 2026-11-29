// Times for snooze and pause, in the reader's own time zone (their saved
// notification zone, which starts as the browser's).

type Parts = {
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
  weekday: number;
};

const WEEKDAYS: Record<string, number> = { Sun: 0, Mon: 1, Tue: 2, Wed: 3, Thu: 4, Fri: 5, Sat: 6 };

const formatters = new Map<string, Intl.DateTimeFormat>();

function formatter(zone: string): Intl.DateTimeFormat {
  let f = formatters.get(zone);
  if (!f) {
    f = new Intl.DateTimeFormat('en-US', {
      timeZone: zone,
      hourCycle: 'h23',
      year: 'numeric',
      month: 'numeric',
      day: 'numeric',
      hour: 'numeric',
      minute: 'numeric',
      weekday: 'short',
    });
    formatters.set(zone, f);
  }
  return f;
}

/** A valid IANA zone, or the browser's own when it is not one. */
export function safeZone(zone: string | undefined): string {
  if (zone) {
    try {
      formatter(zone);
      return zone;
    } catch {
      // fall through
    }
  }
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
  } catch {
    return 'UTC';
  }
}

/** The wall-clock parts of an instant in a zone. */
export function partsIn(at: Date, zone: string): Parts {
  const out: Record<string, string> = {};
  for (const part of formatter(zone).formatToParts(at)) out[part.type] = part.value;
  return {
    year: Number(out.year),
    month: Number(out.month),
    day: Number(out.day),
    hour: Number(out.hour) % 24,
    minute: Number(out.minute),
    weekday: WEEKDAYS[out.weekday] ?? 0,
  };
}

function offsetMs(at: Date, zone: string): number {
  const p = partsIn(at, zone);
  const asUTC = Date.UTC(p.year, p.month - 1, p.day, p.hour, p.minute);
  return asUTC - Math.floor(at.getTime() / 60_000) * 60_000;
}

/**
 * The instant a wall-clock time happens in a zone. Day overflow is fine
 * (day 32 is the 1st of next month). A time skipped by a clock change moves
 * forward by the change.
 */
export function zonedTime(
  zone: string,
  year: number,
  month: number,
  day: number,
  hour: number,
  minute = 0
): Date {
  const guess = Date.UTC(year, month - 1, day, hour, minute);
  let at = new Date(guess - offsetMs(new Date(guess), zone));
  const second = offsetMs(at, zone);
  at = new Date(guess - second);
  return at;
}

function sameDay(a: Parts, b: Parts): boolean {
  return a.year === b.year && a.month === b.month && a.day === b.day;
}

export const SNOOZE_PRESETS = ['hour', 'later', 'tomorrow', 'monday'] as const;
export type SnoozePreset = (typeof SNOOZE_PRESETS)[number];

/** Slack-style snooze choices. "Later today" only while it is still today. */
export function snoozePresets(now: Date, zone: string): { key: SnoozePreset; at: Date }[] {
  const z = safeZone(zone);
  const today = partsIn(now, z);
  const later = new Date(now.getTime() + 3 * 3_600_000);
  const tomorrow = zonedTime(z, today.year, today.month, today.day + 1, 9);
  const toMonday = (8 - today.weekday) % 7 || 7;
  const monday = zonedTime(z, today.year, today.month, today.day + toMonday, 9);
  const out: { key: SnoozePreset; at: Date }[] = [
    { key: 'hour', at: new Date(now.getTime() + 3_600_000) },
  ];
  if (sameDay(partsIn(later, z), today)) out.push({ key: 'later', at: later });
  out.push({ key: 'tomorrow', at: tomorrow });
  // Tomorrow already is Monday: one choice is enough.
  if (monday.getTime() !== tomorrow.getTime()) out.push({ key: 'monday', at: monday });
  return out;
}

export const PAUSE_PRESETS = ['30m', '1h', 'tomorrow'] as const;
export type PausePreset = (typeof PAUSE_PRESETS)[number];

export function pausePresets(now: Date, zone: string): { key: PausePreset; at: Date }[] {
  const z = safeZone(zone);
  const today = partsIn(now, z);
  return [
    { key: '30m', at: new Date(now.getTime() + 30 * 60_000) },
    { key: '1h', at: new Date(now.getTime() + 3_600_000) },
    { key: 'tomorrow', at: zonedTime(z, today.year, today.month, today.day + 1, 9) },
  ];
}

const pad = (n: number) => String(n).padStart(2, '0');

/** A `datetime-local` value for an instant, in the zone. */
export function toLocalInput(at: Date, zone: string): string {
  const p = partsIn(at, safeZone(zone));
  return `${p.year}-${pad(p.month)}-${pad(p.day)}T${pad(p.hour)}:${pad(p.minute)}`;
}

/** The instant a `datetime-local` value means in the zone, or null. */
export function fromLocalInput(value: string, zone: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(value);
  if (!m) return null;
  const [, y, mo, d, h, mi] = m.map(Number);
  return zonedTime(safeZone(zone), y, mo, d, h, mi);
}

/** The longest snooze or pause the server accepts. */
export const MAX_AHEAD_MS = 30 * 24 * 3_600_000;

/** Whether an instant is a valid snooze or pause end. */
export function withinWindow(at: Date | null, now = new Date()): at is Date {
  return (
    Boolean(at) && at!.getTime() > now.getTime() && at!.getTime() - now.getTime() <= MAX_AHEAD_MS
  );
}

/** "Tue 9:00", or just "9:00" when it is today, in the reader's language and zone. */
export function shortWhen(at: Date, zone: string, language: string, now = new Date()): string {
  const z = safeZone(zone);
  const time = new Intl.DateTimeFormat(language, {
    timeZone: z,
    hour: 'numeric',
    minute: '2-digit',
  }).format(at);
  if (sameDay(partsIn(at, z), partsIn(now, z))) return time;
  const days = (at.getTime() - now.getTime()) / 86_400_000;
  const day = new Intl.DateTimeFormat(language, {
    timeZone: z,
    ...(days < 6 ? { weekday: 'short' } : { day: 'numeric', month: 'short' }),
  }).format(at);
  return `${day} ${time}`;
}
