import type { Page, Route } from '../../fixtures';

/** The day `offset` days from `now`, as `YYYY-MM-DD`. */
export function dayFrom(now: string, offset = 0): string {
  const day = new Date(now);
  day.setUTCDate(day.getUTCDate() + offset);
  return day.toISOString().slice(0, 10);
}

/** Midday UTC of that day, so no time zone the tests run in moves it to another date. */
export const middayFrom = (now: string, offset = 0): string => `${dayFrom(now, offset)}T12:00:00Z`;

const escapeForPattern = (path: string): string => path.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Matches one API path exactly, query aside. `:id` stands for a number. */
export const api = (path: string): RegExp =>
  new RegExp(
    `^https?://localhost:9999${escapeForPattern(path).replace(/:id/g, '(\\d+)')}(?:\\?.*)?$`
  );

/** Answers a GET from its URL and the `:id` in its path. `null` answers 404. */
export type ReadAnswer = (url: URL, id: string) => object | null;

/** Stubs GET only: a write falls through to the recorder unless a spec stubs it. */
export async function stubRead(page: Page, path: string, answer: ReadAnswer): Promise<void> {
  const pattern = api(path);
  await page.route(pattern, (route: Route) => {
    if (route.request().method() !== 'GET') return route.fallback();
    const url = new URL(route.request().url());
    const json = answer(url, pattern.exec(url.href)?.[1] ?? '');
    return json
      ? route.fulfill({ json })
      : route.fulfill({ status: 404, json: { error: 'not_found' } });
  });
}

const numberParam = (url: URL, name: string, fallback: number): number =>
  Number(url.searchParams.get(name) ?? fallback);

/** Slices rows by `limit` and `offset`. `size` is the page the server serves without a limit. */
export function byOffset<T>(rows: T[], url: URL, size = 100) {
  const limit = numberParam(url, 'limit', size);
  const offset = numberParam(url, 'offset', 0);
  return {
    rows: rows.slice(offset, offset + limit),
    paging: { limit, offset, total: rows.length, hasMore: offset + limit < rows.length },
  };
}

/** Slices rows by `page` and `page_size`, 50 a page unless the URL says otherwise. */
export function byPage<T>(rows: T[], url: URL) {
  const page = numberParam(url, 'page', 1);
  const pageSize = numberParam(url, 'page_size', 50);
  return {
    rows: rows.slice((page - 1) * pageSize, page * pageSize),
    paging: { page, pageSize, hasMore: page * pageSize < rows.length },
  };
}

/** Keeps the rows in the status the URL asks for, or all of them. */
export function inStatus<T extends { status?: string }>(rows: T[], url: URL): T[] {
  const status = url.searchParams.get('status');
  return status ? rows.filter((row) => row.status === status) : rows;
}
