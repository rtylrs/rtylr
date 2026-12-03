export const LABEL_COLORS = [
  '#ef4444',
  '#f97316',
  '#eab308',
  '#22c55e',
  '#3b82f6',
  '#8b5cf6',
  '#ec4899',
  '#64C5B9',
];

/** Cycles the palette so labels created one after another get different colors. */
export function nextLabelColor(existingCount: number): string {
  return LABEL_COLORS[existingCount % LABEL_COLORS.length];
}
