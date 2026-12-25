import { createOneKitClient, getOneKitErrorMessage } from '@voxire/api';
import { z } from 'zod';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { ReportServiceClient } from '@voxire/voxie/finance/report/v1/client';
import type { TaxConfig, PLReport } from '../services/financeApi';
import { taxConfigSchema, plReportSchema } from '../schemas/tax';
import { toLocalIso } from '../lib/date';

const TAX_CONFIG_KEY = ['finance', 'tax-config'] as const;

/**
 * Finance settings carry the default rate as the default tax of new invoice
 * lines, so a change of default refreshes them as well as the list.
 */
function refreshAfterDefaultChange(qc: ReturnType<typeof useQueryClient>): void {
  void qc.invalidateQueries({ queryKey: TAX_CONFIG_KEY });
  void qc.invalidateQueries({ queryKey: ['finance', 'settings'] });
}

const reportClient = createOneKitClient(ReportServiceClient, 'finance');

export function useTaxConfig() {
  return useQuery({
    queryKey: TAX_CONFIG_KEY,
    queryFn: async () => {
      const res = await reportClient.listTaxConfig({});
      return z.array(taxConfigSchema).default([]).parse(res.configs) as TaxConfig[];
    },
  });
}

export function useCreateTaxConfig() {
  const qc = useQueryClient();
  const { t } = useTranslation('financeCommon');
  return useMutation({
    mutationFn: (data: { name: string; rate: number; isDefault: boolean }) =>
      reportClient.createTaxConfig({
        name: data.name,
        rate: data.rate,
        // The service stores vat, sales_tax, gst or other; it rejected 'sales'.
        type: 'vat',
        isDefault: data.isDefault,
      }),
    onSuccess: (_res, data) => {
      if (data.isDefault) refreshAfterDefaultChange(qc);
      else void qc.invalidateQueries({ queryKey: TAX_CONFIG_KEY });
    },
    onError: (error) => toast.error(getOneKitErrorMessage(error, t('financeErrors.generic'))),
  });
}

/** Makes a rate the default; the previous default stops being one. */
export function useSetDefaultTaxConfig() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => reportClient.setDefaultTaxConfig({ id }),
    onSuccess: () => refreshAfterDefaultChange(qc),
  });
}

/** Maps the short period token used by ProfitLoss.tsx to a report anchor date. */
function periodToAnchor(period: string): { period: string; date: string } {
  const now = new Date();
  const y = now.getFullYear();
  const m = now.getMonth();

  if (period === 'last_month') {
    return { period: 'month', date: toLocalIso(new Date(y, m - 1, 15)) };
  }
  if (period === 'quarter' || period === 'year') {
    return { period, date: toLocalIso(now) };
  }
  // default: 'month'
  return { period: 'month', date: toLocalIso(now) };
}

/** Use this hook in ProfitLoss.tsx. Accepts a short period token (month/last_month/quarter/year). */
export function usePLByPeriod(period: string) {
  const anchor = periodToAnchor(period);
  return useQuery({
    queryKey: ['finance', 'pl', 'filter', { period }],
    queryFn: async () => {
      const res = await reportClient.getPLReport(anchor);
      return plReportSchema.parse(res) as PLReport;
    },
    enabled: !!period,
  });
}
