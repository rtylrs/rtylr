import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, renderHook } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { useUpdateProduct } from './useProducts';

afterEach(() => vi.unstubAllGlobals());

it('leaves a field out of the request instead of sending 0 for it', async () => {
  const fetch = vi.fn(
    async (_input: RequestInfo | URL, _init?: RequestInit) =>
      new Response('{"message":"Product updated"}', {
        headers: { 'content-type': 'application/json' },
      })
  );
  vi.stubGlobal('fetch', fetch);
  const { result } = renderHook(() => useUpdateProduct(), {
    wrapper: ({ children }) => (
      <QueryClientProvider client={new QueryClient()}>{children}</QueryClientProvider>
    ),
  });
  await act(() =>
    result.current.mutateAsync({
      id: '7',
      body: {
        name: 'Whole milk',
        sku: 'MLK-1',
        salePrice: 4.5,
        costPrice: undefined,
        stockQuantity: undefined,
      },
    })
  );
  const put = fetch.mock.calls.find(([, init]) => init?.method === 'PUT');
  const body = JSON.parse(String(put?.[1]?.body));
  expect(body).toMatchObject({ name: 'Whole milk', sale_price: 4.5 });
  expect(body).not.toHaveProperty('stock_quantity');
  expect(body).not.toHaveProperty('cost_price');
});
