import { createOneKitClient } from '@voxire/api';
import { DaySummaryServiceClient } from '@voxire/voxie/pos/day_summary/v1/client';
import { useCallback, useEffect, useState } from 'react';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import type { DaySummary } from '../../shared/types/pos';
import { buildLocalDaySummary, localDate, normalizeDaySummaryResponse } from './cashDrawerSummary';
import { fetchSessionCash } from '../close-session/sessionCash';

const daySummaryClient = createOneKitClient(DaySummaryServiceClient, 'pos');

export function useDaySummary(date?: string) {
  const [summary, setSummary] = useState<DaySummary | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const drawerOpeningFloat = useCashDrawerStore((s) => s.openingFloat);
  const movements = useCashDrawerStore((s) => s.movements);
  const drawerCurrency = useTillCurrencyStore((s) => s.drawerCurrency);
  const activeSessionOpeningFloat = useRegisterSessionStore((s) => s.activeSession?.openingFloat);
  const openingFloat =
    drawerOpeningFloat > 0 ? drawerOpeningFloat : (activeSessionOpeningFloat ?? drawerOpeningFloat);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    const requestDate = date?.trim() || localDate();
    try {
      // The session figure is best effort: without it the summary still loads
      // and expected cash falls back to this device's own drawer, labelled so.
      const [res, sessionCash] = await Promise.all([
        daySummaryClient.daySummary({ date: requestDate }),
        fetchSessionCash().catch(() => null),
      ]);
      const mapped = normalizeDaySummaryResponse(res, {
        date: requestDate,
        openingFloat,
        movements,
        sessionCash,
        currency: drawerCurrency,
      });
      setSummary(mapped);
    } catch (e) {
      setError(e instanceof Error && e.message ? e.message : 'Failed to load day summary');
      setSummary(
        buildLocalDaySummary({
          date: requestDate,
          openingFloat,
          movements,
          currency: drawerCurrency,
        })
      );
    } finally {
      setLoading(false);
    }
  }, [date, openingFloat, movements, drawerCurrency]);

  useEffect(() => {
    void load();
  }, [load]);

  return { summary, loading, error, reload: load };
}
