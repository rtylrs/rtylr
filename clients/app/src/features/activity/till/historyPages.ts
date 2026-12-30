import { toHistoryPage, type HistoryLine, type HistoryPage } from '@voxire/utils/pos-history';
import { auditClient } from '../../../shared/lib/clients';
import type { HistoryRequest } from './filters';

const PAGE_SIZE = 50;
const EXPORT_PAGE_SIZE = 100;
export const EXPORT_LIMIT = 5000;
// Lines are read newest first from a fixed place, so repeats are not expected.
// The bound only stops a server that never ends its pages.
const MOST_EXPORT_PAGES = EXPORT_LIMIT / EXPORT_PAGE_SIZE + 1;

/** The server did not say that it used a filter it was asked for. */
export class FiltersNotAppliedError extends Error {
  constructor() {
    super('The History server ignored a filter');
    this.name = 'FiltersNotAppliedError';
  }
}

/** The server gave up: the search reads more lines than it can in time. */
export class SearchTooLongError extends Error {
  constructor() {
    super('The History search took too long');
    this.name = 'SearchTooLongError';
  }
}

const TOO_LONG_CODE = 'history_search_too_long';
const ranOutOfTime = (error: unknown): boolean =>
  typeof error === 'object' && error !== null && 'code' in error && error.code === TOO_LONG_CODE;

/** The reader's access or business is not what this page opened with. */
export class ReaderChangedError extends Error {
  constructor() {
    super('The reader may see something else now');
    this.name = 'ReaderChangedError';
  }
}

const CONFIRMED_FILTERS = [
  ['minAmount', 'min_amount'],
  ['maxAmount', 'max_amount'],
  ['person', 'person'],
  ['group', 'group'],
] as const;

export async function fetchHistoryPage(
  request: HistoryRequest,
  cursor = '',
  limit = PAGE_SIZE
): Promise<HistoryPage> {
  const answer = await auditClient
    .listAudit({
      ...request,
      limit,
      ...(cursor && { cursor }),
    })
    .catch((error: unknown) => {
      throw ranOutOfTime(error) ? new SearchTooLongError() : error;
    });
  const applied = new Set(answer.appliedFilters);
  // An older server ignores filters it does not know, and leaves lines out of a kind.
  if (CONFIRMED_FILTERS.some(([field, name]) => request[field] && !applied.has(name)))
    throw new FiltersNotAppliedError();
  // This page never asks for a person's own lines. The server gives those, of the
  // last day only, to someone who has lost the History permission meanwhile.
  if (answer.scope === 'own') throw new ReaderChangedError();
  return toHistoryPage(answer);
}

export function uniqueLines(pages: readonly HistoryPage[]): HistoryLine[] {
  return [...new Map(pages.flatMap((page) => page.lines).map((line) => [line.id, line])).values()];
}

export interface ExportedLines {
  lines: HistoryLine[];
  /** False when older lines were left out at the limit. */
  complete: boolean;
}

/**
 * Every line of a request, newest first, up to the export limit. `stillReading`
 * is asked before each page is kept, and any failed page fails the whole read,
 * so a file is never made from part of the lines without saying so.
 */
export async function readForExport(
  request: HistoryRequest,
  stillReading: () => boolean,
  onProgress: (count: number) => void
): Promise<ExportedLines> {
  const pages: HistoryPage[] = [];
  let cursor = '';
  for (let read = 0; read < MOST_EXPORT_PAGES; read += 1) {
    const page = await fetchHistoryPage(request, cursor, EXPORT_PAGE_SIZE);
    if (!stillReading() || (pages.length > 0 && page.scope !== pages[0].scope))
      throw new ReaderChangedError();
    pages.push(page);
    const lines = uniqueLines(pages);
    onProgress(Math.min(lines.length, EXPORT_LIMIT));
    cursor = page.nextCursor ?? '';
    if (!cursor)
      return { lines: lines.slice(0, EXPORT_LIMIT), complete: lines.length <= EXPORT_LIMIT };
    if (lines.length >= EXPORT_LIMIT)
      return { lines: lines.slice(0, EXPORT_LIMIT), complete: false };
  }
  return { lines: uniqueLines(pages).slice(0, EXPORT_LIMIT), complete: false };
}
