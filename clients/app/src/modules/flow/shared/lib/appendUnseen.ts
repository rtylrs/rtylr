/**
 * Adds a page's rows to the list read so far, leaving out any row an earlier
 * page already gave. A task created between two page reads shifts the next
 * page, so a row already read can come back on it.
 */
export function appendUnseen<T extends { id: unknown }>(all: T[], rows: readonly T[]): void {
  const seen = new Set(all.map((row) => String(row.id)));
  for (const row of rows) {
    const id = String(row.id);
    if (seen.has(id)) continue;
    seen.add(id);
    all.push(row);
  }
}
