import { createOneKitClient } from '@voxire/api';
import { DaySummaryServiceClient } from '@voxire/voxie/pos/day_summary/v1/client';
import { useCallback, useEffect, useState } from 'react';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import type { DaySummary } from '../../shared/types/pos';
import { buildLocalDaySummary, normalizeDaySummaryResponse } from './cashDrawerSummary';

const daySummaryClient = createOneKitClient(DaySummaryServiceClient, 'pos');

export function useDaySummary(date?: string) {
  const [summary, setSummary] = useState<DaySummary | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const drawerOpeningFloat = useCashDrawerStore((s) => s.openingFloat);
  const movements = useCashDrawerStore((s) => s.movements);
  const activeSessionOpeningFloat = useRegisterSessionStore((s) => s.activeSession?.openingFloat);
  const openingFloat =
    drawerOpeningFloat > 0 ? drawerOpeningFloat : (activeSessionOpeningFloat ?? drawerOpeningFloat);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    const requestDate = date?.trim() || new Date().toISOString().slice(0, 10);
    try {
      const res = await daySummaryClient.daySummary({ date: requestDate });
      const mapped = normalizeDaySummaryResponse(res, {
        date: requestDate,
        openingFloat,
        movements,
      });
      setSummary(mapped);
    } catch (e) {
      setError(e instanceof Error && e.message ? e.message : 'Failed to load day summary');
      setSummary(
        buildLocalDaySummary({
          date: requestDate,
          openingFloat,
          movements,
        })
      );
    } finally {
      setLoading(false);
    }
  }, [date, openingFloat, movements]);

  useEffect(() => {
    void load();
  }, [load]);

  return { summary, loading, error, reload: load };
}
