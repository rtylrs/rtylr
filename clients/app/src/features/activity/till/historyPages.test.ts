import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '@voxire/voxie/pos/audit/v1/client';

const { listAudit } = vi.hoisted(() => ({ listAudit: vi.fn() }));
vi.mock('../../../shared/lib/clients', () => ({ auditClient: { listAudit } }));

import {
  EXPORT_LIMIT,
  FiltersNotAppliedError,
  ReaderChangedError,
  SearchTooLongError,
  fetchHistoryPage,
  readForExport,
} from './historyPages';

const request = { from: 'a', to: 'b' };
const reading = (): boolean => true;
const ignore = (): void => undefined;

/** A server with this many lines, all written in the same second. */
function serve(total: number): void {
  listAudit.mockImplementation(async ({ cursor, limit }) => {
    const start = Number(cursor ?? 0);
    const end = Math.min(total, start + limit);
    return {
      logs: Array.from({ length: end - start }, (_, index) => ({
        id: String(total - start - index),
        action: 'order.voided',
        createdAt: '2026-12-14T08:00:00Z',
      })),
      nextCursor: end < total ? String(end) : '',
      scope: 'location',
    };
  });
}

beforeEach(() => {
  listAudit.mockReset();
});

describe('readForExport', () => {
  it('reads every line once in bounded pages', async () => {
    serve(250);
    const progress = vi.fn();
    const { lines, complete } = await readForExport(request, reading, progress);
    expect(complete).toBe(true);
    expect(new Set(lines.map((line) => line.id)).size).toBe(250);
    expect(listAudit.mock.calls.map(([asked]) => asked.limit)).toEqual([100, 100, 100]);
    expect(progress.mock.calls.map(([count]) => count)).toEqual([100, 200, 250]);
  });

  it('is complete with exactly the limit and says so when one more is left', async () => {
    serve(EXPORT_LIMIT);
    let read = await readForExport(request, reading, ignore);
    expect([read.lines.length, read.complete]).toEqual([EXPORT_LIMIT, true]);

    serve(EXPORT_LIMIT + 1);
    read = await readForExport(request, reading, ignore);
    expect([read.lines.length, read.complete]).toEqual([EXPORT_LIMIT, false]);
    // The oldest line is the one left out.
    expect(read.lines.some((line) => line.id === '1')).toBe(false);
  });

  it('drops a line the server repeats', async () => {
    const line = { id: '1', action: 'order.voided', createdAt: '2026-12-14T08:00:00Z' };
    listAudit
      .mockResolvedValueOnce({ logs: [line], nextCursor: 'x', scope: 'location' })
      .mockResolvedValueOnce({ logs: [line], nextCursor: '', scope: 'location' });
    const { lines, complete } = await readForExport(request, reading, ignore);
    expect([lines.length, complete]).toEqual([1, true]);
  });

  it('does not end quietly when a server never ends its pages', async () => {
    listAudit.mockResolvedValue({ logs: [], nextCursor: 'again', scope: 'location' });
    const { complete } = await readForExport(request, reading, ignore);
    expect(complete).toBe(false);
    expect(listAudit.mock.calls.length).toBeLessThan(60);
  });

  it('gives nothing when the last page fails', async () => {
    serve(EXPORT_LIMIT);
    const answer = listAudit.getMockImplementation();
    listAudit.mockImplementation(async (asked) => {
      if (listAudit.mock.calls.length === 50) throw new Error('offline');
      return answer?.(asked);
    });
    await expect(readForExport(request, reading, ignore)).rejects.toThrow('offline');
  });

  it('stops when the reader or what they may see changes midway', async () => {
    serve(250);
    let asked = 0;
    await expect(readForExport(request, () => (asked += 1) < 2, ignore)).rejects.toBeInstanceOf(
      ReaderChangedError
    );
    listAudit
      .mockReset()
      .mockResolvedValueOnce({ logs: [], nextCursor: 'x', scope: 'business' })
      .mockResolvedValueOnce({ logs: [], nextCursor: '', scope: 'location' });
    await expect(readForExport(request, reading, ignore)).rejects.toBeInstanceOf(
      ReaderChangedError
    );
  });
});

describe('fetchHistoryPage', () => {
  it('refuses the own lines a person gets who lost the History permission', async () => {
    const line = { id: '1', action: 'order.voided', createdAt: '2026-12-14T08:00:00Z' };
    listAudit.mockResolvedValue({ logs: [line], nextCursor: '', scope: 'own' });
    const asked = { ...request, locationId: '2' };
    await expect(fetchHistoryPage(asked)).rejects.toBeInstanceOf(ReaderChangedError);
    await expect(readForExport(asked, reading, ignore)).rejects.toBeInstanceOf(ReaderChangedError);
  });

  it('refuses lines a server did not narrow by amount, person or kind', async () => {
    listAudit.mockResolvedValue({ logs: [], nextCursor: '', scope: 'business' });
    await expect(fetchHistoryPage({ ...request, person: 'Maya' })).rejects.toBeInstanceOf(
      FiltersNotAppliedError
    );
    // An older server leaves the drawer counts out of the cash lines.
    await expect(fetchHistoryPage({ ...request, group: 'cash' })).rejects.toBeInstanceOf(
      FiltersNotAppliedError
    );
    await expect(fetchHistoryPage(request)).resolves.toMatchObject({ lines: [] });
    listAudit.mockResolvedValue({
      logs: [],
      nextCursor: '',
      scope: 'business',
      appliedFilters: ['min_amount'],
    });
    await expect(fetchHistoryPage({ ...request, minAmount: '5' })).resolves.toBeTruthy();
    await expect(
      fetchHistoryPage({ ...request, minAmount: '5', maxAmount: '9' })
    ).rejects.toBeInstanceOf(FiltersNotAppliedError);
  });
});

describe('a search the server gave up on', () => {
  it('is told apart from any other failure, and makes no file', async () => {
    listAudit.mockRejectedValue(
      new ApiError(422, JSON.stringify({ code: 'history_search_too_long', message: 'x' }))
    );
    await expect(fetchHistoryPage(request)).rejects.toBeInstanceOf(SearchTooLongError);
    await expect(readForExport(request, reading, ignore)).rejects.toBeInstanceOf(
      SearchTooLongError
    );
    for (const other of [
      new ApiError(422, JSON.stringify({ message: 'x' })),
      new ApiError(500, JSON.stringify({ message: 'Failed to list History' })),
    ]) {
      listAudit.mockRejectedValue(other);
      await expect(fetchHistoryPage(request)).rejects.toBe(other);
    }
  });
});
