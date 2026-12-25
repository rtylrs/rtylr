// @vitest-environment happy-dom
import React from 'react';
import { renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const client = vi.hoisted(() => ({ listAccounts: vi.fn() }));
vi.mock('@voxire/api', () => ({ createOneKitClient: () => client }));

import { useSettleAccounts } from './useSettleAccounts';

const account = (id: string, code: string, overrides: Record<string, unknown> = {}) => ({
  id,
  code,
  name: `Account ${code}`,
  type: 'asset',
  currency: 'LBP',
  isActive: true,
  ...overrides,
});

function open(enabled = true) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return renderHook(() => useSettleAccounts('LBP', enabled), {
    wrapper: ({ children }: { children: React.ReactNode }) =>
      React.createElement(QueryClientProvider, { client: queryClient }, children),
  });
}

describe('useSettleAccounts', () => {
  beforeEach(() => vi.clearAllMocks());

  it('offers the accounts the server takes, from every page', async () => {
    client.listAccounts
      .mockResolvedValueOnce({
        hasMore: true,
        accounts: [
          account('1', '1000'),
          account('2', '1010'),
          account('3', '1210'),
          account('4', '1050-8'),
          account('5', '1060-8'),
          account('6', '1090'),
        ],
      })
      .mockResolvedValueOnce({
        hasMore: false,
        accounts: [
          account('7', '1020', { currency: 'USD' }),
          account('8', '2000', { type: 'liability' }),
          account('9', '1030', { isActive: undefined }),
          account('10', '', { name: 'Petty cash' }),
        ],
      });
    const { result } = open();
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(result.current.data).toEqual([
      { id: '2', name: '1010 Account 1010' },
      { id: '10', name: 'Petty cash' },
    ]);
    expect(client.listAccounts.mock.calls.map(([request]) => request.page)).toEqual([1, 2]);
  });

  it('reads nothing until it is needed', () => {
    open(false);
    expect(client.listAccounts).not.toHaveBeenCalled();
  });
});
