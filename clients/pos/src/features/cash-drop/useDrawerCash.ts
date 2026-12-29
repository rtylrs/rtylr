import { useEffect, useMemo, useRef, useState } from 'react';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { fetchSessionCash, type SessionCashFigures } from '../close-session/sessionCash';
import { useCloseIdentity } from '../close-session/useCloseIdentity';
import { withinLimit } from '../offline-queue/sendLimit';
import { countUnsent } from '../offline-queue/sessionQueue';

const READ_LIMIT_MS = 10_000;
/** Sending a queue changes it many times in a row: read once it is quiet. */
const QUIET_MS = 400;

export interface DrawerCash {
  /** `device` is what this browser recorded, for when the server's count cannot be read. */
  source: 'reading' | 'server' | 'device';
  openingFloat: number;
  expectedCash: number;
  currency?: string;
  /** Something is still on this device. The server may have it all the same, when only its answer was lost. */
  waiting: boolean;
}

/** The drawer's cash as the server counts it, or null for who may not see it. */
export function useDrawerCash(): DrawerCash | null {
  const origin = useCloseIdentity();
  const revision = useRegisterSessionStore((s) => s.cashRevision);
  const sessionId = useRegisterSessionStore((s) => s.activeSession?.id);
  const cashReadable = useCashDrawerStore((s) => s.cashReadable);
  const openingFloat = useCashDrawerStore((s) => s.openingFloat);
  const movements = useCashDrawerStore((s) => s.movements);
  const expectedCash = useCashDrawerStore((s) => s.expectedCash);
  const entries = useCashMovementQueueStore((s) => s.queue);
  const sales = useOfflineQueueStore((s) => s.queue);
  const drawerCurrency = useTillCurrencyStore((s) => s.drawerCurrency ?? s.currencies[0]?.code);
  // An undo that waits, or is refused, changes the figure from the queue.
  const local = useMemo(() => expectedCash(), [expectedCash, movements, openingFloat, entries]);
  const generation = `${origin}:${revision}`;
  const [read, setRead] = useState<{ generation: string; figures: SessionCashFigures | null }>();
  const started = useRef<string | undefined>(undefined);
  const [asked, setAsked] = useState(0);

  useEffect(() => {
    const again = () => setAsked((count) => count + 1);
    const events = ['online', 'offline', 'focus'];
    events.forEach((name) => window.addEventListener(name, again));
    return () => events.forEach((name) => window.removeEventListener(name, again));
  }, []);

  useEffect(() => {
    let active = true;
    const load = async () => {
      started.current = generation;
      const figures = await withinLimit(fetchSessionCash(), READ_LIMIT_MS).catch(() => null);
      if (active) setRead({ generation, figures });
    };
    const timer = setTimeout(() => void load(), started.current === generation ? QUIET_MS : 0);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [generation, movements, entries, sales, asked]);

  if (!cashReadable) return null;
  const waiting = sessionId !== undefined && countUnsent(sessionId) > 0;
  const current = read?.generation === generation ? read : undefined;
  if (current?.figures) {
    const { figures } = current;
    return {
      source: 'server',
      openingFloat: figures.openingFloat,
      expectedCash: figures.expectedCash,
      currency: figures.currency ?? drawerCurrency,
      waiting,
    };
  }
  if (openingFloat == null || local == null) return null;
  return { source: current ? 'device' : 'reading', openingFloat, expectedCash: local, currency: drawerCurrency, waiting };
}
