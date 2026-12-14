/** Quick effort chips (minutes), pick a small win when energy is low. */
export const EFFORT_PRESETS = [15, 30, 60, 120, 240, 480] as const;

/** One day of effort is one working day, not 24 hours. */
export const WORKDAY_MINUTES = 480;

/** Largest effort a task can carry: 20 working days. */
export const MAX_EFFORT_MINUTES = 20 * WORKDAY_MINUTES;

export function formatEffortMinutes(m: number | undefined): string {
  if (m == null || m <= 0) return '-';
  if (m < 60) return `${m}m`;
  if (m >= WORKDAY_MINUTES && m % (WORKDAY_MINUTES / 2) === 0) {
    const d = m / WORKDAY_MINUTES;
    return Number.isInteger(d) ? `${d}d` : `${d.toFixed(1)}d`;
  }
  const h = m / 60;
  return Number.isInteger(h) ? `${h}h` : `${h.toFixed(1)}h`;
}

/**
 * Turns what someone typed in the Custom effort box into whole minutes.
 * Accepts "90m", "3h", "1.5d", "2d", "1h 30m" (case-insensitive, spaces ignored,
 * comma or dot decimals). Returns null when the text is not a usable effort:
 * empty, unparseable, zero, or above MAX_EFFORT_MINUTES.
 */
export function parseEffortInput(raw: string): number | null {
  const text = raw.toLowerCase().replace(/\s+/g, '').replace(/,/g, '.');
  // Every character must belong to a number-and-unit pair, so "3x" or a bare
  // "90" is rejected rather than guessed at.
  if (!/^(\d+(\.\d+)?[dhm])+$/.test(text)) return null;
  const unit = { d: WORKDAY_MINUTES, h: 60, m: 1 } as const;
  let total = 0;
  for (const [, amount, u] of text.matchAll(/(\d+(?:\.\d+)?)([dhm])/g)) {
    total += Number(amount) * unit[u as keyof typeof unit];
  }
  const minutes = Math.round(total);
  return minutes > 0 && minutes <= MAX_EFFORT_MINUTES ? minutes : null;
}
