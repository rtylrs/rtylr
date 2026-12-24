import { forgetCountCurrencies } from './draftCurrencies';
import { drawerMovement } from './drawerMovement';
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

export interface PreparedClose {
  cash: SessionCashFigures | null;
  unsent: number;
  count: ReadyCount | Extract<SessionCount, { kind: 'blocked' }>;
  money: string;
  movement: string | undefined;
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
  const activity = () => activeSession?.scope ? drawerMovement(activeSession.id) : undefined;
  const movement = current() ? activity() : null;
  const money = pending();
  const result = current() ? await readSessionCount(origin) : null;
  const count: PreparedClose['count'] = result && current() && movement !== null && movement === activity() && money === pending()
    ? prepareCount(result)
    : { kind: 'blocked', reason: 'identity' };
  if (activeSession?.scope && current() && result?.kind === 'blocked' && result.reason !== 'offline') {
    forgetCountCurrencies(activeSession.scope);
  }
  return { count, movement: movement ?? undefined, cash: count.kind === 'cash' ? count.cash : null, unsent: unsentInOpenSession(), money };
}

export function countKey(count: ReadyCount): string {
  const cash = count.kind === 'cash' ? count.cash : null;
  return JSON.stringify([count.kind, count.baseCurrency, count.otherCurrencies,
    cash?.expectedCash, cash?.otherCurrencies.map(item => item.expectedCash)]);
}
