import React, { useMemo, useState } from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { createOneKitClient } from '@voxire/api';
import { bindServiceOperation, withScreenOverrides } from '@voxire/ui';
import { ProductServiceClient } from '@voxire/voxie/erp/product/v1/client';
import type { GetProductRequest } from '@voxire/voxie/erp/product/v1/types';
import { uiMetadata } from '@voxire/voxie/ui/metadata';
import { createReadScreens } from './createReadScreens';

const service = 'erp.product.v1.ProductService';
const labels = {
  loading: 'Loading',
  empty: 'No records',
  failed: 'Unable to load',
  back: 'Back',
  open: 'Open',
  label: (key: string) => (key === 'name' ? 'Name' : key === 'id' ? 'ID' : key),
};

function fixture(send: typeof fetch, cache = new QueryClient()) {
  const client = createOneKitClient(ProductServiceClient, 'erp', { fetch: send });
  const screens = createReadScreens(
    bindServiceOperation(client, service, 'listProducts', uiMetadata),
    bindServiceOperation(client, service, 'getProduct', uiMetadata),
    {
      rows: (response) => response.products,
      detail: (response) => response.product,
      identify: (row) => String(row.id),
      request: (row): GetProductRequest => ({ id: String(row.id) }),
    }
  );
  const { list: List, detail: Detail } = withScreenOverrides(screens, {});
  function Catalog({ scope, search = '' }: { scope: string[]; search?: string }) {
    const request = useMemo(() => ({ search, categoryId: '1', limit: 10, offset: 0 }), [search]);
    const [selected, open] = useState<GetProductRequest>();
    return (
      <QueryClientProvider client={cache}>
        {selected ? (
          <Detail labels={labels} scope={scope} request={selected} back={() => open(undefined)} />
        ) : (
          <List labels={labels} scope={scope} request={request} open={open} />
        )}
      </QueryClientProvider>
    );
  }
  return Catalog;
}

describe('linked service reads', () => {
  it('fetches again on return and never caches request keys or responses', async () => {
    const cache = new QueryClient();
    const cacheEvent = vi.fn();
    const unsubscribe = cache.getQueryCache().subscribe(cacheEvent);
    const send = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(
        Response.json({
          products: [
            { id: '21', name: 'Coffee' },
            { id: '42', name: 'Tea', description: 'Unlisted description' },
          ],
        })
      )
      .mockResolvedValueOnce(
        Response.json({ product: { id: '42', name: 'Green tea', stock_quantity: 8 } })
      )
      .mockResolvedValueOnce(Response.json({ products: [{ id: '21', name: 'Fresh coffee' }] }));
    const Catalog = fixture(send, cache);
    const view = render(<Catalog scope={['north', 'user', '1']} search="private search" />);
    expect(await screen.findByRole('table', { name: 'Products' })).toBeTruthy();
    expect(cache.getQueryCache().getAll()).toHaveLength(0);
    expect(screen.queryByText('Unlisted description')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Open Tea' }));
    expect(await screen.findByRole('heading', { name: 'Green tea' })).toBeTruthy();
    expect(cache.getQueryCache().getAll()).toHaveLength(0);
    expect(String(send.mock.calls[1][0])).toContain('/erp/product/v1/products/42');
    fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.queryByText('Coffee')).toBeNull();
    expect(await screen.findByText('Fresh coffee')).toBeTruthy();
    expect(send).toHaveBeenCalledTimes(3);
    view.unmount();
    expect(cache.getQueryCache().getAll()).toHaveLength(0);
    expect(cacheEvent).not.toHaveBeenCalled();
    unsubscribe();
  });

  it('keeps navigation available after a denied read and separates access scopes', async () => {
    const send = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(Response.json({ products: [{ id: '42', name: 'Tea' }] }))
      .mockResolvedValueOnce(Response.json({ message: 'Denied' }, { status: 403 }))
      .mockResolvedValueOnce(Response.json({ products: [{ id: '42', name: 'Tea' }] }))
      .mockResolvedValueOnce(Response.json({ products: [] }));
    const Catalog = fixture(send);
    const view = render(<Catalog scope={['north', 'user', '1']} />);
    fireEvent.click(await screen.findByRole('button', { name: 'Open Tea' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Unable to load');
    fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(await screen.findByText('Tea')).toBeTruthy();
    view.rerender(<Catalog scope={['north', 'user', '2']} />);
    expect(screen.queryByText('Tea')).toBeNull();
    expect(await screen.findByText('No records')).toBeTruthy();
    expect(send).toHaveBeenCalledTimes(4);
  });

  it('ignores late responses after search and scope changes', async () => {
    let finishSearch!: (response: Response) => void;
    let finishScope!: (response: Response) => void;
    const oldSearch = new Promise<Response>((resolve) => {
      finishSearch = resolve;
    });
    const oldScope = new Promise<Response>((resolve) => {
      finishScope = resolve;
    });
    const send = vi
      .fn<typeof fetch>()
      .mockReturnValueOnce(oldSearch)
      .mockReturnValueOnce(oldScope)
      .mockResolvedValueOnce(Response.json({ products: [{ id: '3', name: 'Current' }] }));
    const Catalog = fixture(send);
    const scope = ['north', 'user', '1'];
    const view = render(<Catalog scope={scope} search="first" />);
    view.rerender(<Catalog scope={scope} search="second" />);
    view.rerender(<Catalog scope={['south', 'user', '2']} search="second" />);
    expect(await screen.findByText('Current')).toBeTruthy();
    await act(async () => {
      finishSearch(Response.json({ products: [{ id: '1', name: 'Stale' }] }));
      finishScope(Response.json({ message: 'Denied' }, { status: 403 }));
    });
    expect(screen.queryByText('Stale')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByText('Current')).toBeTruthy();
    expect(send).toHaveBeenCalledTimes(3);
  });
});
