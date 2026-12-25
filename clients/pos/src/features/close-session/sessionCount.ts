import { createOneKitClient } from '@voxire/api';
import { ApiError, SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import type {
  GetSessionCountCurrenciesResponse,
  SessionCountCurrency,
} from '@voxire/voxie/pos/session/v1/types';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import {
  activeCloseScope,
  canCloseWithoutOperator,
  closeIdentity,
  sameCloseOperator,
  subscribeCloseIdentity,
} from './closeIdentity';
import {
  CloseIdentityError,
  InvalidCurrentSessionError,
  isCloseAccessError,
  lostDrawerConnection,
  NoOpenRegisterSessionError,
  resolveCloseSessionId,
} from './closeSessionWorkflow';
import { fetchSessionCashForId, type SessionCashFigures } from './sessionCash';

const sessionClient = createOneKitClient(SessionServiceClient, 'pos');

export type CountCurrency = { currency: string; minorUnits: number };

export type SessionCount =
  | { kind: 'cash'; cash: SessionCashFigures }
  | { kind: 'blind'; baseCurrency: CountCurrency; otherCurrencies: CountCurrency[] }
  | { kind: 'blocked'; reason: 'none' | 'identity' | 'invalid' | 'unavailable' | 'offline' | 'denied' };

export function countCurrency(item: SessionCountCurrency | undefined): CountCurrency | null {
  const { currency, minorUnits } = item ?? {};
  if (typeof currency !== 'string' || !/^[A-Z]{3}$/.test(currency)) return null;
  if (minorUnits !== 0 && minorUnits !== 2 && minorUnits !== 3) return null;
  return { currency, minorUnits };
}

function blindCount(response: GetSessionCountCurrenciesResponse): SessionCount {
  const baseCurrency = countCurrency(response?.baseCurrency);
  if (!baseCurrency || !Array.isArray(response.otherCurrencies)) {
    return { kind: 'blocked', reason: 'invalid' };
  }
  const seen = new Set([baseCurrency.currency]);
  const otherCurrencies: CountCurrency[] = [];
  for (const item of response.otherCurrencies) {
    const other = countCurrency(item);
    if (!other || seen.has(other.currency)) return { kind: 'blocked', reason: 'invalid' };
    seen.add(other.currency);
    otherCurrencies.push(other);
  }
  return { kind: 'blind', baseCurrency, otherCurrencies };
}

/** A refusal on the cash route alone can lead to an independently authorized blind count. */
export async function readSessionCount(origin: string): Promise<SessionCount> {
  const stale = { kind: 'blocked', reason: 'identity' } as const;
  const { activeSession: session, cashRevision } = useRegisterSessionStore.getState();
  const operator = activeCloseScope();
  const current = () =>
    cashRevision === useRegisterSessionStore.getState().cashRevision &&
    origin === closeIdentity() && (operator ? sameCloseOperator(operator) : canCloseWithoutOperator());
  if (!session || !current()) return stale;
  const stop = subscribeCloseIdentity();
  let refusedCash = false;
  try {
    const id = await resolveCloseSessionId(origin, operator?.locationId ?? null);
    if (!current()) return stale;
    if (id === null) return { kind: 'blocked', reason: 'none' };
    try {
      const cash = await fetchSessionCashForId(id, origin);
      if (!current()) return stale;
      if (!cash.currency) return { kind: 'blocked', reason: 'invalid' };
      return { kind: 'cash', cash };
    } catch (error) {
      if (!(error instanceof ApiError && error.statusCode === 403)) throw error;
      refusedCash = true;
    }
    if (!current()) return stale;
    const response = await sessionClient.getSessionCountCurrencies({ id: String(id) });
    return current() ? blindCount(response) : stale;
  } catch (error) {
    if (!current() || error instanceof CloseIdentityError || error instanceof NoOpenRegisterSessionError) {
      return stale;
    }
    if (error instanceof InvalidCurrentSessionError) return { kind: 'blocked', reason: 'invalid' };
    if (!refusedCash && lostDrawerConnection(error)) return { kind: 'blocked', reason: 'offline' };
    return { kind: 'blocked', reason: isCloseAccessError(error) ? 'denied' : 'unavailable' };
  } finally {
    stop();
  }
}
