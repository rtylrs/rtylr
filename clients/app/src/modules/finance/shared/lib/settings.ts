import { create } from 'zustand';
import { createJSONStorage, persist } from 'zustand/middleware';
import { createTenantStateStorage } from '@voxire/api';
import { useUserStore } from '../../../../shared/stores/userStore';
import type { Currency } from './money';

export const DEFAULT_CATEGORY_COLOR = '#14b8a6';

export interface FinanceSettings {
  currency: Currency;
  defaultTaxRate: number;
  invoicePrefix: string;
  fiscalYearStartMonth: number; // 1 - 12
  lateFeePercent: number;
  lateFeeGraceDays: number;
  companyName: string;
  companyEmail: string;
  brandColor: string;
  logoUrl: string;
  invoiceNotes: string;
  setSetting: <K extends keyof FinanceSettings>(key: K, value: FinanceSettings[K]) => void;
  reset: () => void;
}

const DEFAULTS = {
  currency: 'USD' as Currency,
  defaultTaxRate: 8.5,
  invoicePrefix: 'INV',
  fiscalYearStartMonth: 1,
  lateFeePercent: 1.5,
  lateFeeGraceDays: 7,
  companyName: '',
  companyEmail: '',
  brandColor: '#10b981',
  logoUrl: '',
  invoiceNotes: 'Thank you for your business!',
};

let suspendingPersist = false;

export const useSettings = create<FinanceSettings>()(
  persist(
    (set) => ({
      ...DEFAULTS,
      setSetting: (key, value) => set({ [key]: value } as Partial<FinanceSettings>),
      reset: () => set({ ...DEFAULTS }),
    }),
    {
      name: 'rtylr-finance-settings',
      storage: createJSONStorage(() => {
        const tenantStorage = createTenantStateStorage();
        return {
          getItem: (name: string) => tenantStorage.getItem(name),
          setItem: (name: string, value: string) => {
            if (suspendingPersist) return;
            tenantStorage.setItem(name, value);
          },
          removeItem: (name: string) => {
            if (suspendingPersist) return;
            tenantStorage.removeItem(name);
          },
        };
      }),
    }
  )
);

useUserStore.subscribe((state, previous) => {
  if (state.user?.businessId === previous.user?.businessId) return;
  suspendingPersist = true;
  try {
    useSettings.setState({ ...DEFAULTS });
  } finally {
    suspendingPersist = false;
  }
  void useSettings.persist.rehydrate();
});
