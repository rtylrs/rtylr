import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { isoMinorUnits, useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { pendingMoneyAtClose, sendBeforeClose } from '../offline-queue/sendQueues';
import { countUnsent, hasWaitingMoney } from '../offline-queue/sessionQueue';
import { closeIdentity } from './closeIdentity';
import { readSessionCount, type CountCurrency, type SessionCount } from './sessionCount';
import type { SessionCashFigures } from './sessionCash';

export type ReadyCount = Exclude<SessionCount, { kind: 'blocked' }> & {
  baseCurrency: CountCurrency;
  otherCurrencies: CountCurrency[];
};

export interface CloseFigures {
  cash: SessionCashFigures | null;
  unsent: number;
}

export interface PreparedClose extends CloseFigures {
  count: ReadyCount | Extract<SessionCount, { kind: 'blocked' }>;
  money: string;
}

export function hasSomethingToSend(): boolean {
  return useOfflineQueueStore.getState().online && hasWaitingMoney();
}

export function unsentInOpenSession(): number {
  const sessionId = useRegisterSessionStore.getState().activeSession?.id;
  return sessionId == null ? 0 : countUnsent(sessionId);
}

function prepareCount(result: SessionCount): PreparedClose['count'] {
  if (result.kind !== 'cash') return result;
  const { currency, otherCurrencies } = result.cash;
  if (!currency) return { kind: 'blocked', reason: 'invalid' };
  const { currencies } = useTillCurrencyStore.getState();
  const describe = (currency: string) => ({
    currency,
    minorUnits: currencies.find(c => c.code === currency)?.minorUnits ?? isoMinorUnits(currency),
  });
  return { ...result, baseCurrency: describe(currency), otherCurrencies: otherCurrencies.map(c => describe(c.currency)) };
}

/** Only the initial and review reads drain. The final check already owns the send turn. */
export async function readCloseFigures(drain = true): Promise<PreparedClose> {
  const origin = closeIdentity();
  const { activeSession, cashRevision } = useRegisterSessionStore.getState();
  const current = () => origin === closeIdentity() &&
    cashRevision === useRegisterSessionStore.getState().cashRevision &&
    activeSession === useRegisterSessionStore.getState().activeSession;
  if (drain && hasSomethingToSend()) await sendBeforeClose();
  const pending = () => activeSession ? pendingMoneyAtClose(activeSession.id) : '';
  const money = pending();
  const result = current() ? await readSessionCount(origin) : null;
  const count: PreparedClose['count'] = result && current() && money === pending()
    ? prepareCount(result)
    : { kind: 'blocked', reason: 'identity' };
  return { count, cash: count.kind === 'cash' ? count.cash : null, unsent: unsentInOpenSession(), money };
}

export function countKey(count: ReadyCount): string {
  const cash = count.kind === 'cash' ? count.cash : null;
  return JSON.stringify([count.kind, count.baseCurrency, count.otherCurrencies,
    cash?.expectedCash, cash?.otherCurrencies.map(item => item.expectedCash)]);
}

export function figuresKey(expectedCash: number, others: SessionCashFigures['otherCurrencies'] = []): string {
  return JSON.stringify([expectedCash, ...others.map((other) => [other.currency, other.expectedCash])]);
}
