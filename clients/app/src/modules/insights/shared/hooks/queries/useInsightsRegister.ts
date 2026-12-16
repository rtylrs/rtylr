import { createOneKitClient } from '@voxire/api';
import { useQuery, type UseQueryResult } from '@tanstack/react-query';
import { RegisterServiceClient } from '@voxire/voxie/insights/register/v1/client';
import type {
  CurrencyAmount,
  DrawerCurrencyDifference as WireDrawerCurrencyDifference,
} from '@voxire/voxie/insights/register/v1/types';
import type { ExactCurrencyAmount } from '../../utils/exactMoney';

const registerClient = createOneKitClient(RegisterServiceClient, 'insights');

export type CashOutGroupBy = 'type' | 'category' | 'supplier' | 'location';
export type WasteCostGroupBy = 'product' | 'location';

export interface RegisterLocationOption {
  id: string;
  name: string;
  isActive: boolean;
  currency: string;
}

export interface RegisterPagination {
  page: number;
  limit: number;
  total: number;
  totalPages: number;
  hasNext: boolean;
  hasPrev: boolean;
}

export interface CashOutGroupItem {
  key: string;
  label: string;
  isUnassigned: boolean;
  entryCount: number;
  totals: ExactCurrencyAmount[];
  baseTotals: ExactCurrencyAmount[];
  missingBaseAmountCount: number;
}

export interface CashOutReportData {
  from: string;
  to: string;
  timezone: string;
  groupBy: CashOutGroupBy;
  entryCount: number;
  totals: ExactCurrencyAmount[];
  baseTotals: ExactCurrencyAmount[];
  missingBaseAmountCount: number;
  groups: CashOutGroupItem[];
  pagination: RegisterPagination;
}

export interface CashOutReportParams {
  from: string;
  to: string;
  locationId?: string;
  groupBy: CashOutGroupBy;
  page: number;
  limit?: number;
}

export interface DrawerCurrencyDifferenceItem {
  currency: string;
  minorUnits: number;
  overAmount: string;
  shortAmount: string;
  netAmount: string;
  overCount: number;
  shortCount: number;
  exactCount: number;
}

export interface CashierDrawerDifferenceItem {
  cashierKey: string;
  cashierName: string;
  isUnassigned: boolean;
  sessionCount: number;
  currencies: DrawerCurrencyDifferenceItem[];
}

export interface DrawerDifferencesReportData {
  from: string;
  to: string;
  timezone: string;
  countedSessionsCount: number;
  openSessionsExcluded: number;
  uncountedSessionsExcluded: number;
  uncountedCurrencyCountsExcluded: number;
  totals: DrawerCurrencyDifferenceItem[];
  cashiers: CashierDrawerDifferenceItem[];
  pagination: RegisterPagination;
}

export interface DrawerDifferencesReportParams {
  from: string;
  to: string;
  locationId?: string;
  page: number;
  limit?: number;
}

export interface WasteCostGroupItem {
  key: string;
  label: string;
  isUnassigned: boolean;
  unit?: string;
  entryCount: number;
  quantity?: string;
  totals: ExactCurrencyAmount[];
  missingCostEntryCount: number;
  estimatedEntryCount: number;
}

export interface WasteCostReportData {
  from: string;
  to: string;
  timezone: string;
  groupBy: WasteCostGroupBy;
  entryCount: number;
  totals: ExactCurrencyAmount[];
  isEstimated: boolean;
  costLayerEntryCount: number;
  fallbackProductCostEntryCount: number;
  missingCostEntryCount: number;
  groups: WasteCostGroupItem[];
  pagination: RegisterPagination;
}

export interface WasteCostReportParams {
  from: string;
  to: string;
  locationId?: string;
  groupBy: WasteCostGroupBy;
  page: number;
  limit?: number;
}

function mapCurrencyAmounts(items: CurrencyAmount[] | undefined): ExactCurrencyAmount[] {
  return (items ?? []).map((item) => ({
    currency: item.currency ?? '',
    amount: item.amount ?? '0',
    minorUnits: item.minorUnits ?? 2,
  }));
}

function mapDrawerCurrencyDifferences(
  items: WireDrawerCurrencyDifference[] | undefined
): DrawerCurrencyDifferenceItem[] {
  return (items ?? []).map((item) => ({
    currency: item.currency ?? '',
    minorUnits: item.minorUnits ?? 2,
    overAmount: item.overAmount ?? '0',
    shortAmount: item.shortAmount ?? '0',
    netAmount: item.netAmount ?? '0',
    overCount: item.overCount ?? 0,
    shortCount: item.shortCount ?? 0,
    exactCount: item.exactCount ?? 0,
  }));
}

export function useRegisterLocations(): UseQueryResult<RegisterLocationOption[]> {
  return useQuery<RegisterLocationOption[]>({
    queryKey: ['insights-register-locations'],
    queryFn: async (): Promise<RegisterLocationOption[]> => {
      const locations: RegisterLocationOption[] = [];
      let page = 1;
      for (;;) {
        const res = await registerClient.listRegisterLocations({ page, limit: 100 });
        for (const loc of res.locations ?? []) {
          locations.push({
            id: String(loc.id ?? ''),
            name: loc.name ?? '',
            isActive: loc.isActive ?? true,
            currency: loc.currency ?? '',
          });
        }
        if (!res.pagination?.hasNext || page >= 20) {
          break;
        }
        page += 1;
      }
      return locations;
    },
  });
}

export function useRegisterCashOut(
  params: CashOutReportParams,
  enabled = true
): UseQueryResult<CashOutReportData> {
  const limit = params.limit ?? 20;
  return useQuery<CashOutReportData>({
    queryKey: [
      'insights-register-cash-out',
      {
        from: params.from,
        to: params.to,
        locationId: params.locationId ?? '',
        groupBy: params.groupBy,
        page: params.page,
        limit,
      },
    ],
    enabled,
    queryFn: async (): Promise<CashOutReportData> => {
      const res = await registerClient.getCashOutReport({
        from: params.from || undefined,
        to: params.to || undefined,
        locationId: params.locationId ? params.locationId : undefined,
        groupBy: params.groupBy,
        page: params.page,
        limit,
      });
      const pag = res.pagination;
      return {
        from: res.from ?? params.from,
        to: res.to ?? params.to,
        timezone: res.timezone ?? 'UTC',
        groupBy: (res.groupBy as CashOutGroupBy) || params.groupBy,
        entryCount: res.entryCount ?? 0,
        totals: mapCurrencyAmounts(res.totals),
        baseTotals: mapCurrencyAmounts(res.baseTotals),
        missingBaseAmountCount: res.missingBaseAmountCount ?? 0,
        groups: (res.groups ?? []).map((group) => ({
          key: group.key ?? '',
          label: group.label ?? '',
          isUnassigned: Boolean(group.isUnassigned),
          entryCount: group.entryCount ?? 0,
          totals: mapCurrencyAmounts(group.totals),
          baseTotals: mapCurrencyAmounts(group.baseTotals),
          missingBaseAmountCount: group.missingBaseAmountCount ?? 0,
        })),
        pagination: {
          page: pag?.page ?? params.page,
          limit: pag?.limit ?? limit,
          total: pag?.total ?? 0,
          totalPages: pag?.totalPages ?? 0,
          hasNext: Boolean(pag?.hasNext),
          hasPrev: Boolean(pag?.hasPrev),
        },
      };
    },
  });
}

export function useRegisterDrawerDifferences(
  params: DrawerDifferencesReportParams,
  enabled = true
): UseQueryResult<DrawerDifferencesReportData> {
  const limit = params.limit ?? 20;
  return useQuery<DrawerDifferencesReportData>({
    queryKey: [
      'insights-register-drawer-differences',
      {
        from: params.from,
        to: params.to,
        locationId: params.locationId ?? '',
        page: params.page,
        limit,
      },
    ],
    enabled,
    queryFn: async (): Promise<DrawerDifferencesReportData> => {
      const res = await registerClient.getDrawerDifferencesReport({
        from: params.from || undefined,
        to: params.to || undefined,
        locationId: params.locationId ? params.locationId : undefined,
        page: params.page,
        limit,
      });
      const pag = res.pagination;
      return {
        from: res.from ?? params.from,
        to: res.to ?? params.to,
        timezone: res.timezone ?? 'UTC',
        countedSessionsCount: res.countedSessionsCount ?? 0,
        openSessionsExcluded: res.openSessionsExcluded ?? 0,
        uncountedSessionsExcluded: res.uncountedSessionsExcluded ?? 0,
        uncountedCurrencyCountsExcluded: res.uncountedCurrencyCountsExcluded ?? 0,
        totals: mapDrawerCurrencyDifferences(res.totals),
        cashiers: (res.cashiers ?? []).map((cashier) => ({
          cashierKey: cashier.cashierKey ?? '',
          cashierName: cashier.cashierName ?? '',
          isUnassigned: Boolean(cashier.isUnassigned),
          sessionCount: cashier.sessionCount ?? 0,
          currencies: mapDrawerCurrencyDifferences(cashier.currencies),
        })),
        pagination: {
          page: pag?.page ?? params.page,
          limit: pag?.limit ?? limit,
          total: pag?.total ?? 0,
          totalPages: pag?.totalPages ?? 0,
          hasNext: Boolean(pag?.hasNext),
          hasPrev: Boolean(pag?.hasPrev),
        },
      };
    },
  });
}

export function useRegisterWasteCost(
  params: WasteCostReportParams,
  enabled = true
): UseQueryResult<WasteCostReportData> {
  const limit = params.limit ?? 20;
  return useQuery<WasteCostReportData>({
    queryKey: [
      'insights-register-waste-cost',
      {
        from: params.from,
        to: params.to,
        locationId: params.locationId ?? '',
        groupBy: params.groupBy,
        page: params.page,
        limit,
      },
    ],
    enabled,
    queryFn: async (): Promise<WasteCostReportData> => {
      const res = await registerClient.getWasteCostReport({
        from: params.from || undefined,
        to: params.to || undefined,
        locationId: params.locationId ? params.locationId : undefined,
        groupBy: params.groupBy,
        page: params.page,
        limit,
      });
      const pag = res.pagination;
      return {
        from: res.from ?? params.from,
        to: res.to ?? params.to,
        timezone: res.timezone ?? 'UTC',
        groupBy: (res.groupBy as WasteCostGroupBy) || params.groupBy,
        entryCount: res.entryCount ?? 0,
        totals: mapCurrencyAmounts(res.totals),
        isEstimated: Boolean(res.isEstimated),
        costLayerEntryCount: res.costLayerEntryCount ?? 0,
        fallbackProductCostEntryCount: res.fallbackProductCostEntryCount ?? 0,
        missingCostEntryCount: res.missingCostEntryCount ?? 0,
        groups: (res.groups ?? []).map((group) => ({
          key: group.key ?? '',
          label: group.label ?? '',
          isUnassigned: Boolean(group.isUnassigned),
          unit: group.unit ?? undefined,
          entryCount: group.entryCount ?? 0,
          quantity: group.quantity ?? undefined,
          totals: mapCurrencyAmounts(group.totals),
          missingCostEntryCount: group.missingCostEntryCount ?? 0,
          estimatedEntryCount: group.estimatedEntryCount ?? 0,
        })),
        pagination: {
          page: pag?.page ?? params.page,
          limit: pag?.limit ?? limit,
          total: pag?.total ?? 0,
          totalPages: pag?.totalPages ?? 0,
          hasNext: Boolean(pag?.hasNext),
          hasPrev: Boolean(pag?.hasPrev),
        },
      };
    },
  });
}
