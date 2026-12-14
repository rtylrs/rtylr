import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { createOneKitClient } from '@voxire/api';
import { CurrencyServiceClient } from '@voxire/voxie/hub/currency/v1/client';
import type { ListExchangeRatesResponse } from '@voxire/voxie/hub/currency/v1/types';
import { posBusinessStorage } from '../services/storage/posTenantStorage';

/** A currency the business takes at the till, with the rate the till knows. */
export interface TillCurrency {
  code: string;
  /** Decimals its amounts carry: 2 for USD and LBP, 3 for KWD, 0 for JPY. */
  minorUnits: number;
  /**
   * How much of this currency one unit of the base buys (1 USD = 89500 LBP),
   * as the server last gave it. "1" for the base; absent while none is known.
   */
  rate?: string;
}

interface TillCurrencyState {
  base: TillCurrency | null;
  /** The base first, then every other accepted currency. */
  currencies: TillCurrency[];
  /** When the rates were last read from the server, ISO time. */
  fetchedAt: string | null;
  /**
   * The open session's own currency as the server gave it: the location's,
   * otherwise the base. Kept for offline use; null until first read.
   */
  drawerCurrency: string | null;
}

interface TillCurrencyActions {
  /** Reads the business's currencies and rates. Offline, the last ones stay. */
  refresh: () => Promise<void>;
  setDrawerCurrency: (code: string) => void;
  clear: () => void;
}

const currencyClient = createOneKitClient(CurrencyServiceClient, 'pos');

/** ISO 4217 decimals as the browser knows them; 2 for a code it does not. */
export function isoMinorUnits(code: string): number {
  try {
    return (
      new Intl.NumberFormat('en-US', { style: 'currency', currency: code }).resolvedOptions()
        .maximumFractionDigits ?? 2
    );
  } catch {
    return 2;
  }
}

export function tillCurrenciesFrom(response: ListExchangeRatesResponse): Pick<TillCurrencyState, 'base' | 'currencies'> {
  const baseCode = response.baseCurrency.trim().toUpperCase();
  const base: TillCurrency = { code: baseCode, minorUnits: isoMinorUnits(baseCode), rate: '1' };
  const others = response.rates
    .filter((rate) => rate.code.toUpperCase() !== baseCode)
    .map<TillCurrency>((rate) => ({
      code: rate.code.toUpperCase(),
      minorUnits: rate.minorUnits ?? isoMinorUnits(rate.code),
      ...(rate.rate ? { rate: rate.rate } : {}),
    }));
  return { base, currencies: [base, ...others] };
}

export const useTillCurrencyStore = create<TillCurrencyState & TillCurrencyActions>()(
  persist(
    (set) => ({
      base: null,
      currencies: [],
      fetchedAt: null,
      drawerCurrency: null,
      refresh: async () => {
        const response = await currencyClient.listExchangeRates({});
        set({ ...tillCurrenciesFrom(response), fetchedAt: new Date().toISOString() });
      },
      setDrawerCurrency: (code) => set({ drawerCurrency: code.trim().toUpperCase() || null }),
      clear: () => set({ base: null, currencies: [], fetchedAt: null, drawerCurrency: null }),
    }),
    {
      name: 'pos-till-currencies',
      storage: posBusinessStorage,
      skipHydration: true,
      partialize: (state) => ({
        base: state.base,
        currencies: state.currencies,
        fetchedAt: state.fetchedAt,
        drawerCurrency: state.drawerCurrency,
      }),
    }
  )
);
