import { create } from 'zustand';
import { useUserStore } from '../../../../shared/stores/userStore';
import type { Currency } from './money';

export const DEFAULT_CATEGORY_COLOR = '#14b8a6';

/** The Finance settings every page reads. The server keeps them per business. */
export interface FinanceSettingsValues {
  /** The business base currency. */
  currency: Currency;
  /** The default tax from the Tax page, 0 when there is none. */
  defaultTaxRate: number;
  invoicePrefix: string;
  companyName: string;
  companyEmail: string;
  brandColor: string;
  invoiceNotes: string;
}

export interface FinanceSettings extends FinanceSettingsValues {
  /** The business whose server settings are applied, or null before they load. */
  loadedFor: string | null;
  apply: (businessId: string, values: FinanceSettingsValues) => void;
}

export const FINANCE_SETTINGS_DEFAULTS: FinanceSettingsValues = {
  currency: 'USD',
  defaultTaxRate: 0,
  invoicePrefix: 'INV',
  companyName: '',
  companyEmail: '',
  brandColor: '#10b981',
  invoiceNotes: '',
};

export const useSettings = create<FinanceSettings>()((set) => ({
  ...FINANCE_SETTINGS_DEFAULTS,
  loadedFor: null,
  apply: (businessId, values) => set({ ...values, loadedFor: businessId }),
}));

// Another business's settings must never show, even for a moment.
useUserStore.subscribe((state, previous) => {
  if (state.user?.businessId === previous.user?.businessId) return;
  useSettings.setState({ ...FINANCE_SETTINGS_DEFAULTS, loadedFor: null });
});
