import { useCallback, useEffect, useRef, useState } from 'react';
import { getOneKitErrorMessage } from '@voxire/api';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { localDate } from '../day-summary/cashDrawerSummary';
import type { HistoryGroup, HistoryLine, HistoryScope } from '@voxire/utils/pos-history';
import { fetchHistoryPage } from './historyApi';

export interface HistoryFilters {
  day: string;
  /** True shows only this register; the default view (decision 40). */
  thisRegister: boolean;
  employeeId: string | null;
  group: HistoryGroup | null;
}

export function defaultHistoryFilters(): HistoryFilters {
  return {
    day: localDate(),
    thisRegister: true,
    employeeId: null,
    group: null,
  };
}

export function useHistory(filters: HistoryFilters) {
  const locationId = useTerminalContextStore((s) => s.locationId);
  const terminalId = useTerminalContextStore((s) => s.terminalId);
  const operatorToken = useEmployeeSessionStore((s) => s.employee?.operatorToken ?? null);
  const [lines, setLines] = useState<HistoryLine[]>([]);
  const [scope, setScope] = useState<HistoryScope | null>(null);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [loadMoreFailed, setLoadMoreFailed] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Each load takes the next number; a slower earlier load never replaces a
  // newer one's lines when the filters change quickly.
  const generation = useRef(0);

  const query = useCallback(
    (cursor: string | null) => {
      if (!locationId) return null;
      return fetchHistoryPage({
        locationId,
        day: filters.day,
        terminalId: filters.thisRegister ? terminalId : null,
        employeeId: filters.employeeId,
        group: filters.group,
        cursor,
        operatorToken,
      });
    },
    [
      locationId,
      terminalId,
      operatorToken,
      filters.day,
      filters.thisRegister,
      filters.employeeId,
      filters.group,
    ]
  );

  const reload = useCallback(async () => {
    const current = ++generation.current;
    const request = query(null);
    if (!request) {
      setLines([]);
      setNextCursor(null);
      setError(null);
      return;
    }
    setLoading(true);
    setError(null);
    setLoadMoreFailed(false);
    try {
      const page = await request;
      if (current !== generation.current) return;
      setLines(page.lines);
      setNextCursor(page.nextCursor);
      setScope(page.scope);
    } catch (e) {
      if (current !== generation.current) return;
      setLines([]);
      setNextCursor(null);
      setError(getOneKitErrorMessage(e, ''));
    } finally {
      if (current === generation.current) setLoading(false);
    }
  }, [query]);

  const loadMore = useCallback(async () => {
    if (!nextCursor || loadingMore) return;
    const current = generation.current;
    const request = query(nextCursor);
    if (!request) return;
    setLoadingMore(true);
    setLoadMoreFailed(false);
    try {
      const page = await request;
      if (current !== generation.current) return;
      setLines((existing) => {
        const seen = new Set(existing.map((line) => line.id));
        return [...existing, ...page.lines.filter((line) => !seen.has(line.id))];
      });
      setNextCursor(page.nextCursor);
    } catch {
      // The pages already loaded stay; the same page can be asked for again.
      if (current === generation.current) setLoadMoreFailed(true);
    } finally {
      setLoadingMore(false);
    }
  }, [nextCursor, loadingMore, query]);

  useEffect(() => {
    void reload();
  }, [reload]);

  return {
    lines,
    scope,
    hasMore: nextCursor !== null,
    loading,
    loadingMore,
    loadMoreFailed,
    error,
    hasLocation: locationId !== null,
    reload,
    loadMore,
  };
}
