import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { createOneKitClient } from '@voxire/api';
import { bindServiceOperation } from '@voxire/ui';
import { ApiError, ProductServiceClient } from '@voxire/voxie/erp/product/v1/client';

const service = 'erp.product.v1.ProductService';
const metadata = {
  'erp.product.v1.ProductService.getProduct': {
    label: 'Product', titleField: 'name', columns: ['id', 'name'],
  },
} as const;

describe('generated service operation bindings', () => {
  it('uses the generated path, response decoder and operation hints from a React screen', async () => {
    const send = vi.fn<typeof fetch>().mockResolvedValue(Response.json({
      product: { id: '42', name: 'Fixture tea', stock_quantity: 8 },
    }));
    const client = createOneKitClient(ProductServiceClient, 'erp', { fetch: send });
    const { execute, hints } = bindServiceOperation(client, service, 'getProduct', metadata);
    function Detail() {
      const [title, setTitle] = React.useState('');
      return <button onClick={async () => {
        const { product } = await execute({ id: '42' });
        setTitle(`${product?.name}: ${product?.stockQuantity}`);
      }}>{title || hints?.label}</button>;
    }
    render(<Detail />);
    expect(send).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Product' }));
    expect(await screen.findByText('Fixture tea: 8')).toBeTruthy();
    expect(send).toHaveBeenCalledTimes(1);
    expect(String(send.mock.calls[0][0])).toContain('/erp/product/v1/products/42');
  });

  it('propagates the generated permission error without retrying a different operation', async () => {
    const send = vi.fn<typeof fetch>().mockResolvedValue(Response.json({ message: 'Denied' }, { status: 403 }));
    const client = createOneKitClient(ProductServiceClient, 'erp', { fetch: send });
    const list = bindServiceOperation(client, service, 'listProducts', metadata);
    expect(list.hints).toBeUndefined();
    const response = list.execute({ search: 'tea', categoryId: '1', limit: 10, offset: 0 });
    await expect(response).rejects.toBeInstanceOf(ApiError);
    await expect(response).rejects.toMatchObject({ statusCode: 403 });
    expect(send).toHaveBeenCalledTimes(1);
  });
});
