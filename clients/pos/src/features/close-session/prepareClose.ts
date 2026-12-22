import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { sendBeforeClose } from '../offline-queue/sendQueues';
import { countUnsent, hasWaitingMoney } from '../offline-queue/sessionQueue';
import { closeIdentity } from './closeIdentity';
import { readSessionCount } from './sessionCount';
import type { SessionCashFigures } from './sessionCash';

export interface CloseFigures {
  /** Null when the server could not be read. */
  cash: SessionCashFigures | null;
  /** Sales and cash entries of this session the server still does not have. */
  unsent: number;
}

/** Whether the till has something to send before the drawer's figures are right. */
export function hasSomethingToSend(): boolean {
  return useOfflineQueueStore.getState().online && hasWaitingMoney();
}

export function unsentInOpenSession(): number {
  const sessionId = useRegisterSessionStore.getState().activeSession?.id;
  return sessionId == null ? 0 : countUnsent(sessionId);
}

/** Sends what waits, then reads what the drawer should hold. */
export async function readCloseFigures(): Promise<CloseFigures> {
  const origin = closeIdentity();
  const { cashRevision } = useRegisterSessionStore.getState();
  if (hasSomethingToSend()) await sendBeforeClose();
  if (cashRevision !== useRegisterSessionStore.getState().cashRevision) {
    return { cash: null, unsent: unsentInOpenSession() };
  }
  const result = await readSessionCount(origin);
  const cash = result.kind === 'cash' ? result.cash : null;
  return { cash, unsent: unsentInOpenSession() };
}

/** What a cashier compares the count with; two readings with the same key look the same. */
export function figuresKey(expectedCash: number, others: SessionCashFigures['otherCurrencies'] = []): string {
  return JSON.stringify([expectedCash, ...others.map((other) => [other.currency, other.expectedCash])]);
}
