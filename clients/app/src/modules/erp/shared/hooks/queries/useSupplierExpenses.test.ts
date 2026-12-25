// @vitest-environment happy-dom
import React from 'react';
import { renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { expect, it, vi } from 'vitest';

const client = vi.hoisted(() => ({ listExpenses: vi.fn() }));
vi.mock('@voxire/api', () => ({
  createOneKitClient: () => client,
  toFiniteNumber: (value: unknown) => Number(value ?? 0),
}));

import { useSupplierExpenses } from './useSupplierExpenses';

it('says how a rejected till expense ended', async () => {
  client.listExpenses.mockResolvedValue({
    expenses: [
      { id: '1', status: 'approved', reviewStatus: 'approved' },
      { id: '2', status: 'rejected', reviewStatus: 'rejected' },
      { id: '3', status: 'rejected', reviewStatus: 'settled' },
      { id: '4', status: 'approved', reviewStatus: 'written_off' },
    ],
  });
  const { result } = renderHook(() => useSupplierExpenses('501'), {
    wrapper: ({ children }: { children: React.ReactNode }) =>
      React.createElement(QueryClientProvider, { client: new QueryClient() }, children),
  });
  await waitFor(() => expect(result.current.isSuccess).toBe(true));
  expect(result.current.data?.map((expense) => expense.status)).toEqual([
    'approved',
    'rejected',
    'settled',
    'written_off',
  ]);
});
