import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { isForbidden, useEmployeeSessionStore } from '../../../shared/stores/employeeSessionStore';
import { useOfflineQueueStore } from '../../../shared/stores/offlineQueueStore';
import { useTerminalContextStore } from '../../../shared/stores/terminalContextStore';
import { refusalCode } from '../../../shared/utils/errorClassify';
import {
  fetchReviewPage,
  NOT_ASSIGNED,
  sendReview,
  type ReviewDecision,
  type ReviewEntry,
  type ReviewSignIn,
} from './reviewApi';

export interface RegisterReviews {
  /** Whether this employee sees the list, or why they get none. False until the server has said so. */
  allowed: boolean;
  online: boolean;
  entries: ReviewEntry[];
  waiting: number;
  hasMore: boolean;
  loading: boolean;
  /** What went wrong with the last read, or null. */
  error: unknown;
  reload: () => Promise<void>;
  loadMore: () => Promise<void>;
  /** Sends a decision. The entry leaves the list once the server has it. */
  decide: (entry: ReviewEntry, decision: ReviewDecision) => Promise<string>;
}

/**
 * The entries a manager can decide on at this location. The till holds no list
 * of what an employee may do, so the server's answer to the first read says it.
 */
export function useRegisterReviews(): RegisterReviews {
  const locationId = useTerminalContextStore((s) => s.locationId);
  const operatorToken = useEmployeeSessionStore((s) => s.employee?.operatorToken ?? null);
  const online = useOfflineQueueStore((s) => s.online);
  const signIn = useMemo<ReviewSignIn | null>(
    () => (locationId && operatorToken ? { locationId, operatorToken } : null),
    [locationId, operatorToken]
  );
  const [allowed, setAllowed] = useState(false);
  const [entries, setEntries] = useState<ReviewEntry[]>([]);
  const [waiting, setWaiting] = useState(0);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<unknown>(null);
  // Each read takes the next number: an answer for an earlier read, or for
  // whoever was signed in before, never lands on the list.
  const generation = useRef(0);
  // Decided here, so a read that started before the decision cannot bring them back.
  const decided = useRef(new Set<string>());

  const read = useCallback(
    async (cursor: string | null) => {
      const current = ++generation.current;
      if (!signIn) return;
      setLoading(true);
      setError(null);
      try {
        const page = await fetchReviewPage(signIn, cursor);
        if (current !== generation.current) return;
        const open = page.entries.filter((entry) => !decided.current.has(entry.id));
        setAllowed(true);
        setEntries((shown) => {
          if (!cursor) return open;
          const seen = new Set(shown.map((entry) => entry.id));
          return [...shown, ...open.filter((entry) => !seen.has(entry.id))];
        });
        setWaiting(Math.max(0, page.waiting - (page.entries.length - open.length)));
        setNextCursor(page.nextCursor);
      } catch (failure) {
        if (current !== generation.current) return;
        if (isForbidden(failure)) {
          // Someone who may approve cash is told what is missing. For everyone
          // else there is nothing to see.
          setAllowed(refusalCode(failure) === NOT_ASSIGNED);
          setEntries([]);
          setWaiting(0);
          setNextCursor(null);
        }
        setError(failure);
      } finally {
        if (current === generation.current) setLoading(false);
      }
    },
    [signIn]
  );

  useEffect(() => {
    // Someone else's list never shows, not even while the new one loads.
    generation.current++;
    decided.current.clear();
    setAllowed(false);
    setEntries([]);
    setWaiting(0);
    setNextCursor(null);
    setLoading(false);
    setError(null);
  }, [signIn]);

  useEffect(() => {
    if (online) void read(null);
  }, [online, read]);

  const reload = useCallback(() => read(null), [read]);
  const loadMore = useCallback(async () => {
    if (nextCursor) await read(nextCursor);
  }, [nextCursor, read]);

  const decide = useCallback(
    async (entry: ReviewEntry, decision: ReviewDecision) => {
      if (!signIn) throw new Error('Nobody is signed in with a PIN.');
      const status = await sendReview(signIn, entry, decision);
      // Sent twice, by leaving the tab and coming back, it still counts once.
      if (!decided.current.has(entry.id)) {
        decided.current.add(entry.id);
        setEntries((shown) => shown.filter((other) => other.id !== entry.id));
        setWaiting((count) => Math.max(0, count - 1));
      }
      return status;
    },
    [signIn]
  );

  return {
    allowed,
    online,
    entries,
    waiting,
    hasMore: nextCursor !== null,
    loading,
    error,
    reload,
    loadMore,
    decide,
  };
}
