import type { ReactNode } from 'react';
import { act, renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { readTenantItem, resetBusinessContextForTests, writeTenantItem } from '@voxire/api';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../shared/stores/userStore';

const client = vi.hoisted(() => ({
  getFinanceSettings: vi.fn(),
  updateFinanceSettings: vi.fn(),
}));
vi.mock('../lib/clients', () => ({ financeSettingsClient: client }));

import {
  financeSettingsKey,
  useFinanceSettings,
  useSaveFinanceSettings,
} from './useFinanceSettings';
import { FINANCE_SETTINGS_DEFAULTS, useSettings } from '../lib/settings';

const LEGACY_KEY = 'rtylr-finance-settings';
const SERVER = {
  companyName: 'Two Shots Coffee',
  billingEmail: '',
  brandColor: '#10b981',
  invoicePrefix: 'INV',
  invoiceNotes: '',
  currency: 'USD',
  defaultTaxRate: 0,
  saved: false,
};

function setBusinessCookie(businessId: number | null): void {
  resetBusinessContextForTests();
  if (businessId === null) {
    document.cookie = 'token=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/';
    return;
  }
  const header = btoa(JSON.stringify({ alg: 'HS256', typ: 'JWT' }));
  const payload = btoa(JSON.stringify({ business_id: businessId, user_id: 1 }));
  document.cookie = `token=${encodeURIComponent(`${header}.${payload}.sig`)}; path=/`;
}

function signIn(options: Parameters<typeof createEffectiveAccess>[1]): void {
  useUserStore.setState({
    user: { businessId: 7, effectiveAccess: createEffectiveAccess('finance', options) },
  });
}

/** What the old browser-only store wrote. */
function keepInBrowser(state: Record<string, unknown>): void {
  writeTenantItem(LEGACY_KEY, JSON.stringify({ state, version: 0 }));
}

async function load() {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  const { result } = renderHook(() => useFinanceSettings(), { wrapper });
  await waitFor(() => expect(result.current.isSuccess).toBe(true));
  return result.current.data;
}

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  setBusinessCookie(7);
  client.getFinanceSettings.mockResolvedValue(SERVER);
  client.updateFinanceSettings.mockImplementation(async (request: Record<string, string>) => ({
    ...SERVER,
    ...request,
    saved: true,
  }));
});

afterEach(() => {
  useSettings.setState({ ...FINANCE_SETTINGS_DEFAULTS, loadedFor: null });
  setBusinessCookie(null);
  useUserStore.getState().logout();
});

describe('settings kept in this browser before the server stored them', () => {
  it('moves what an owner changed here to the server once, then forgets the local copy', async () => {
    signIn({ isOwner: true });
    keepInBrowser({
      companyName: 'Two Shots SAL',
      companyEmail: 'billing@twoshots.example',
      invoicePrefix: 'TS',
      invoiceNotes: 'Thank you for your business!',
      brandColor: '#10b981',
      currency: 'EUR',
      lateFeePercent: 3,
    });

    const settings = await load();

    expect(client.updateFinanceSettings).toHaveBeenCalledTimes(1);
    expect(client.updateFinanceSettings).toHaveBeenCalledWith({
      companyName: 'Two Shots SAL',
      billingEmail: 'billing@twoshots.example',
      brandColor: '#10b981',
      invoicePrefix: 'TS',
      invoiceNotes: '',
    });
    expect(settings?.invoicePrefix).toBe('TS');
    expect(settings?.currency).toBe('USD');
    expect(readTenantItem(LEGACY_KEY)).toBeNull();
  });

  it('never overwrites settings the business already saved', async () => {
    signIn({ isOwner: true });
    client.getFinanceSettings.mockResolvedValue({ ...SERVER, invoicePrefix: 'SRV', saved: true });
    keepInBrowser({ invoicePrefix: 'OLD' });

    expect((await load())?.invoicePrefix).toBe('SRV');
    expect(client.updateFinanceSettings).not.toHaveBeenCalled();
    expect(readTenantItem(LEGACY_KEY)).toBeNull();
  });

  it('leaves the server alone for a member who may not manage the settings', async () => {
    signIn({ permissions: ['finance:invoices:view'] });
    keepInBrowser({ invoicePrefix: 'OLD' });

    expect((await load())?.invoicePrefix).toBe('INV');
    expect(client.updateFinanceSettings).not.toHaveBeenCalled();
    expect(readTenantItem(LEGACY_KEY)).not.toBeNull();
  });

  it('skips values the server would refuse and sends nothing when none are left', async () => {
    signIn({ isAdmin: true });
    keepInBrowser({ invoicePrefix: 'INV 2026', companyEmail: 'not an email' });

    expect((await load())?.invoicePrefix).toBe('INV');
    expect(client.updateFinanceSettings).not.toHaveBeenCalled();
  });

  it('keeps the local copy for next time when the server cannot take it', async () => {
    signIn({ permissions: ['finance:settings:manage'] });
    client.updateFinanceSettings.mockRejectedValue(new Error('offline'));
    keepInBrowser({ invoicePrefix: 'TS' });

    expect((await load())?.invoicePrefix).toBe('INV');
    expect(readTenantItem(LEGACY_KEY)).not.toBeNull();
  });
});

describe('saving the settings', () => {
  it('keeps a save for one business out of the business switched to while it was in flight', async () => {
    signIn({ isOwner: true });
    let finish: (value: unknown) => void = () => {};
    client.updateFinanceSettings.mockImplementation(
      () => new Promise((resolve) => (finish = resolve))
    );
    const queryClient = new QueryClient();
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
    );
    const { result } = renderHook(() => useSaveFinanceSettings(), { wrapper });

    act(() => {
      result.current.mutate({
        companyName: 'Two Shots Coffee',
        companyEmail: '',
        brandColor: '#10b981',
        invoicePrefix: 'TSC',
        invoiceNotes: '',
      });
    });
    await waitFor(() => expect(client.updateFinanceSettings).toHaveBeenCalled());
    useUserStore.setState({ user: { ...useUserStore.getState().user!, businessId: 8 } });
    await act(async () => finish({ ...SERVER, invoicePrefix: 'TSC', saved: true }));
    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(queryClient.getQueryData(financeSettingsKey('7'))).toMatchObject({
      invoicePrefix: 'TSC',
    });
    expect(queryClient.getQueryData(financeSettingsKey('8'))).toBeUndefined();
    expect(useSettings.getState().loadedFor).toBeNull();
    expect(useSettings.getState().invoicePrefix).toBe(FINANCE_SETTINGS_DEFAULTS.invoicePrefix);
  });
});
