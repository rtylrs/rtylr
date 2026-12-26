import React, { useState } from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen } from '@testing-library/react';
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

function fixture(send: typeof fetch) {
  const client = createOneKitClient(ProductServiceClient, 'erp', { fetch: send });
  const screens = createReadScreens(
    bindServiceOperation(client, service, 'listProducts', uiMetadata),
    bindServiceOperation(client, service, 'getProduct', uiMetadata),
    {
      rows: (response) => response.products,
      detail: (response) => response.product,
      identify: (row) => String(row.id),
      request: (row) => ({ id: String(row.id) }),
    }
  );
  const { list: List, detail: Detail } = withScreenOverrides(screens, {});
  const cache = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity } } });
  function Catalog({ scope }: { scope: string[] }) {
    const [selected, open] = useState<GetProductRequest>();
    return (
      <QueryClientProvider client={cache}>
        {selected ? (
          <Detail labels={labels} scope={scope} request={selected} back={() => open(undefined)} />
        ) : (
          <List labels={labels} scope={scope} request={{ search: '', categoryId: '1', limit: 10, offset: 0 }} open={open} />
        )}
      </QueryClientProvider>
    );
  }
  return Catalog;
}

describe('linked service reads', () => {
  it('opens the selected record with the generated client and returns to the list', async () => {
    const send = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(Response.json({ products: [
        { id: '21', name: 'Coffee' },
        { id: '42', name: 'Tea', description: 'Unlisted description' },
      ] }))
      .mockResolvedValueOnce(Response.json({ product: { id: '42', name: 'Green tea' } }));
    const Catalog = fixture(send);
    render(<Catalog scope={['north', 'user', '1']} />);
    expect(await screen.findByRole('table', { name: 'Products' })).toBeTruthy();
    expect(screen.queryByText('Unlisted description')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Open Tea' }));
    expect(await screen.findByRole('heading', { name: 'Green tea' })).toBeTruthy();
    expect(String(send.mock.calls[1][0])).toContain('/erp/product/v1/products/42');
    fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.getByText('Coffee')).toBeTruthy();
    expect(send).toHaveBeenCalledTimes(2);
  });

  it('keeps navigation available after a denied read and separates access scopes', async () => {
    const send = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(Response.json({ products: [{ id: '42', name: 'Tea' }] }))
      .mockResolvedValueOnce(Response.json({ message: 'Denied' }, { status: 403 }))
      .mockResolvedValueOnce(Response.json({ products: [] }));
    const Catalog = fixture(send);
    const view = render(<Catalog scope={['north', 'user', '1']} />);
    fireEvent.click(await screen.findByRole('button', { name: 'Open Tea' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Unable to load');
    fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    view.rerender(<Catalog scope={['north', 'user', '2']} />);
    expect(screen.queryByText('Tea')).toBeNull();
    expect(await screen.findByText('No records')).toBeTruthy();
    expect(send).toHaveBeenCalledTimes(3);
  });
});
