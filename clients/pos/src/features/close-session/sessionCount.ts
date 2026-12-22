import { createOneKitClient } from '@voxire/api';
import { ApiError, SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import type {
  GetSessionCountCurrenciesResponse,
  SessionCountCurrency,
} from '@voxire/voxie/pos/session/v1/types';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { closeIdentity, hasCloseAccount, subscribeCloseIdentity } from './closeIdentity';
import { resolveOpenSessionId } from './closeSessionWorkflow';
import { fetchSessionCashForId, type SessionCashFigures } from './sessionCash';

const sessionClient = createOneKitClient(SessionServiceClient, 'pos');

type CountCurrency = { currency: string; minorUnits: number };

export type SessionCount =
  | { kind: 'cash'; cash: SessionCashFigures }
  | { kind: 'blind'; baseCurrency: CountCurrency; otherCurrencies: CountCurrency[] }
  | { kind: 'blocked'; reason: 'identity' | 'invalid' | 'unavailable' | 'denied' };

function countCurrency(item: SessionCountCurrency | undefined): CountCurrency | null {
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
  const session = useRegisterSessionStore.getState().activeSession;
  if (!session || !hasCloseAccount() || origin !== closeIdentity()) return stale;
  const stop = subscribeCloseIdentity();
  try {
    const id = await resolveOpenSessionId(origin);
    if (origin !== closeIdentity() || id !== session.id) return stale;
    try {
      const cash = await fetchSessionCashForId(id, origin);
      if (origin !== closeIdentity()) return stale;
      if (!cash.currency) return { kind: 'blocked', reason: 'invalid' };
      return { kind: 'cash', cash };
    } catch (error) {
      if (!(error instanceof ApiError && error.statusCode === 403)) throw error;
    }
    if (origin !== closeIdentity()) return stale;
    const response = await sessionClient.getSessionCountCurrencies({ id: String(id) });
    return origin === closeIdentity() ? blindCount(response) : stale;
  } catch (error) {
    if (origin !== closeIdentity()) return stale;
    const denied = error instanceof ApiError && [401, 403, 404].includes(error.statusCode);
    return { kind: 'blocked', reason: denied ? 'denied' : 'unavailable' };
  } finally {
    stop();
  }
}
