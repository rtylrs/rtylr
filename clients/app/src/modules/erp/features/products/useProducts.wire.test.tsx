import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, renderHook } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { useUpdateProduct, type UpdateProductInput } from './useProducts';

afterEach(() => vi.unstubAllGlobals());

/** Saves with the real client and returns what the request held. */
async function save(body: UpdateProductInput['body']): Promise<unknown> {
  const fetch = vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) => saved());
  vi.stubGlobal('fetch', fetch);
  const client = new QueryClient();
  const { result } = renderHook(() => useUpdateProduct(), {
    wrapper: ({ children }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    ),
  });
  await act(() => result.current.mutateAsync({ id: '7', body }));
  const put = fetch.mock.calls.find(([, init]) => init?.method === 'PUT');
  return JSON.parse(String(put?.[1]?.body));
}
const saved = () =>
  new Response('{"message":"Product updated"}', {
    headers: { 'content-type': 'application/json' },
  });
const milk = { name: 'Whole milk', sku: 'MLK-1' };

it('leaves a field out of the request instead of sending 0 for it', async () => {
  const body = await save({
    ...milk,
    salePrice: 4.5,
    costPrice: undefined,
    stockQuantity: undefined,
  });
  expect(body).toMatchObject({ name: 'Whole milk', sale_price: 4.5 });
  expect(body).not.toHaveProperty('stock_quantity');
  expect(body).not.toHaveProperty('cost_price');
});

it('sends a stock of 0, so that a stock can be set to 0', async () => {
  const body = await save({ ...milk, stockQuantity: 0 });
  expect(body).toHaveProperty('stock_quantity', 0);
});
