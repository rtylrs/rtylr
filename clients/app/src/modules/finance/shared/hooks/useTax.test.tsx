import React from 'react';
import { act, renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, expect, it, vi } from 'vitest';

const client = vi.hoisted(() => ({
  createTaxConfig: vi.fn(),
  setDefaultTaxConfig: vi.fn(),
  listTaxConfig: vi.fn(),
  getPLReport: vi.fn(),
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => client,
  getOneKitErrorMessage: (_e: unknown, fallback: string) => fallback,
}));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }));
vi.mock('sonner', () => ({ toast: { error: vi.fn() } }));

import { useCreateTaxConfig, useSetDefaultTaxConfig, useTaxConfig } from './useTax';

let qc: QueryClient;
const wrapper = ({ children }: { children: React.ReactNode }) => (
  <QueryClientProvider client={qc}>{children}</QueryClientProvider>
);
const refreshed = (): unknown[][] =>
  (qc.invalidateQueries as ReturnType<typeof vi.fn>).mock.calls.map(
    ([filters]) => (filters as { queryKey: unknown[] }).queryKey
  );

beforeEach(() => {
  qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  vi.spyOn(qc, 'invalidateQueries');
  client.createTaxConfig.mockReset().mockResolvedValue({});
  client.setDefaultTaxConfig.mockReset().mockResolvedValue({});
});

it('loads an empty list when the service omits configs on first load', async () => {
  client.listTaxConfig.mockResolvedValueOnce({});
  const { result } = renderHook(() => useTaxConfig(), { wrapper });

  await waitFor(() => expect(result.current.status).toBe('success'));
  expect(result.current.data).toEqual([]);
});

it('keeps malformed tax rates in the error state', async () => {
  client.listTaxConfig.mockResolvedValueOnce({ configs: [{ rate: 'invalid' }] });
  const { result } = renderHook(() => useTaxConfig(), { wrapper });

  await waitFor(() => expect(result.current.status).toBe('error'));
});

it('adds a rate with a type the service stores, as the default when asked', async () => {
  const { result } = renderHook(() => useCreateTaxConfig(), { wrapper });

  await act(() => result.current.mutateAsync({ name: 'VAT', rate: 11, isDefault: true }));

  expect(client.createTaxConfig).toHaveBeenCalledWith({
    name: 'VAT',
    rate: 11,
    type: 'vat',
    isDefault: true,
  });
  // New invoice lines read the default through Finance settings.
  expect(refreshed()).toEqual([
    ['finance', 'tax-config'],
    ['finance', 'settings'],
  ]);
});

it('leaves Finance settings alone when the new rate is not the default', async () => {
  const { result } = renderHook(() => useCreateTaxConfig(), { wrapper });

  await act(() => result.current.mutateAsync({ name: 'Reduced', rate: 5, isDefault: false }));

  expect(client.createTaxConfig).toHaveBeenCalledWith(
    expect.objectContaining({ isDefault: false })
  );
  expect(refreshed()).toEqual([['finance', 'tax-config']]);
});

it('makes a rate the default and refreshes the rate new invoice lines start with', async () => {
  const { result } = renderHook(() => useSetDefaultTaxConfig(), { wrapper });

  await act(() => result.current.mutateAsync('8'));

  expect(client.setDefaultTaxConfig).toHaveBeenCalledWith({ id: '8' });
  expect(refreshed()).toEqual([
    ['finance', 'tax-config'],
    ['finance', 'settings'],
  ]);
});
