import { isValidHex, normalizeHex } from './colorUtils';

/** Matches flow_labels.name. */
export const MAX_LABEL_NAME_LENGTH = 100;

/**
 * The label with this name, ignoring case and surrounding spaces, so the
 * picker and Settings refuse the same duplicates. It only sees the labels the
 * portal loaded; the server has the final word.
 */
export function findLabelByName<T extends { name: string }>(
  labels: readonly T[],
  name: string
): T | undefined {
  const wanted = name.trim().toLocaleLowerCase();
  if (!wanted) return undefined;
  return labels.find((label) => label.name.trim().toLocaleLowerCase() === wanted);
}

/**
 * A label colour safe to paint: the stored value comes back unvalidated, and
 * anything but a hex colour (a url(), say) falls back to the dim tone.
 */
export function safeLabelColor(color: string | undefined): string {
  return color && isValidHex(color) ? normalizeHex(color) : 'var(--flow-text-dim)';
}
