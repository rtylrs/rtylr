import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { readableCurrency } from '../open-session/drawerAccess';
import { createOneKitClient } from '@voxire/api';
import { DaySummaryServiceClient } from '@voxire/voxie/pos/day_summary/v1/client';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { stillCounts } from '../../shared/stores/undoneEntries';
import { useSettingsStore } from '../../shared/stores/settingsStore';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { closeIdentity, sameCloseOperator, trustedSessionId } from '../close-session/closeIdentity';
import { useCloseIdentity } from '../close-session/useCloseIdentity';
import { lostDrawerConnection } from '../close-session/closeSessionWorkflow';
import {
  businessSummary,
  buildLocalDaySummary,
  localDate,
  normalizeDaySummaryResponse,
  type VisibleDaySummary,
} from './cashDrawerSummary';
import { fetchSessionCash } from '../close-session/sessionCash';

const daySummaryClient = createOneKitClient(DaySummaryServiceClient, 'pos');

export function useDaySummary(date?: string, includeDrawer = true) {
  const origin = useCloseIdentity();
  const latest = useRef(0);
  const revision = useRegisterSessionStore((s) => s.cashRevision);
  const [result, setResult] = useState<{
    origin: string;
    cashRevision: number;
    summary: VisibleDaySummary | null;
    businessOnly?: VisibleDaySummary;
    error: string | null;
  }>();
  const base = useTillCurrencyStore((s) => s.base?.code);
  const currency = useSettingsStore((s) => s.currency);
  const movements = useCashDrawerStore((s) => s.movements);
  const load = useCallback(async () => {
    const request = ++latest.current;
    const { cashRevision } = useRegisterSessionStore.getState();
    const current = () => request === latest.current && origin === closeIdentity();
    setResult(undefined);
    const requestDate = date?.trim() || localDate();
    const [business, cash] = await Promise.allSettled([
      daySummaryClient.daySummary({ date: requestDate }),
      includeDrawer ? fetchSessionCash() : null,
    ]);
    if (!current()) return;
    const drawer = useCashDrawerStore.getState();
    const offline = cash.status === 'rejected' && lostDrawerConnection(cash.reason);
    const { queue } = useCashMovementQueueStore.getState();
    const verifiedCurrency = drawer.scope && readableCurrency(drawer.scope);
    const local =
      offline &&
      verifiedCurrency &&
      drawer.cashReadable &&
      drawer.opened &&
      drawer.sessionId &&
      drawer.sessionId === trustedSessionId() &&
      drawer.scope?.sessionId === drawer.sessionId &&
      sameCloseOperator(drawer.scope) &&
      drawer.openingFloat != null
        ? {
            date: requestDate,
            movements: movements.filter((movement) => stillCounts(movement, queue)),
            openingFloat: drawer.openingFloat,
            currency: verifiedCurrency,
          }
        : null;
    if (business.status === 'rejected') {
      const error = business.reason;
      setResult({
        origin,
        cashRevision,
        error: error instanceof Error ? error.message : '',
        summary: local && lostDrawerConnection(error) ? buildLocalDaySummary(local) : null,
      });
      return;
    }
    const server = cash.status === 'fulfilled' ? cash.value : null;
    const fallback = server
      ? { date: requestDate, openingFloat: server.openingFloat, sessionCash: server }
      : local;
    const businessOnly = { ...businessSummary(business.value, requestDate), currency: base ?? currency };
    const summary = fallback ? normalizeDaySummaryResponse(business.value, fallback) : businessOnly;
    setResult({ origin, cashRevision, summary, businessOnly, error: null });
  }, [base, currency, date, includeDrawer, movements, origin]);

  useEffect(() => {
    void load();
    return () => {
      latest.current++;
    };
  }, [load]);

  const visible = result?.origin === origin ? result : null;
  return {
    summary: visible?.cashRevision === revision ? visible.summary : (visible?.businessOnly ?? null),
    loading: !visible,
    error: visible?.error ?? null,
    reload: load,
  };
}
