import { beforeEach, describe, expect, it, vi } from 'vitest';

const productClient = vi.hoisted(() => ({ listProducts: vi.fn() }));
const purchaseOrderClient = vi.hoisted(() => ({
  listPurchaseOrders: vi.fn(),
  getPurchaseOrder: vi.fn(),
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: (Client: { name?: string }) =>
    Client.name === 'ProductServiceClient' ? productClient : purchaseOrderClient,
}));

import { fetchAllProducts } from './useProducts';
import { fetchAllPurchaseOrders, fetchPurchaseOrderExport } from '../purchasing/usePurchaseOrders';

describe('ERP export pagination', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('fetches every product page with the active search filters', async () => {
    productClient.listProducts
      .mockResolvedValueOnce({
        products: Array.from({ length: 100 }, (_, index) => ({ id: String(index) })),
        hasMore: true,
      })
      .mockResolvedValueOnce({ products: [{ id: '100' }], hasMore: false });

    const products = await fetchAllProducts({ search: '  coffee ', categoryId: '7' });

    expect(products).toHaveLength(101);
    expect(productClient.listProducts).toHaveBeenNthCalledWith(1, {
      search: 'coffee',
      categoryId: '7',
      limit: 100,
      offset: 0,
    });
    expect(productClient.listProducts).toHaveBeenNthCalledWith(2, {
      search: 'coffee',
      categoryId: '7',
      limit: 100,
      offset: 100,
    });
  });

  it('exports detail line counts, order numbers and destinations in filtered page order', async () => {
    purchaseOrderClient.listPurchaseOrders
      .mockResolvedValueOnce({ purchaseOrders: [{ id: '1' }], hasMore: true })
      .mockResolvedValueOnce({ purchaseOrders: [{ id: '2' }], hasMore: false });
    purchaseOrderClient.getPurchaseOrder
      .mockResolvedValueOnce({
        purchaseOrder: { id: '1', poNumber: 'DEC-42', items: [{ quantity: 8 }, { quantity: 5 }] },
        destinationLocationName: 'Warehouse, East',
      })
      .mockResolvedValueOnce({ purchaseOrder: { id: '2', items: [] } });

    const rows = await fetchPurchaseOrderExport('draft', () => 'Supplier', 'Unavailable');
    expect(purchaseOrderClient.listPurchaseOrders).toHaveBeenLastCalledWith(
      expect.objectContaining({ status: 'draft', page: 2 })
    );
    expect(rows).toMatchObject([
      { id: '1', poNumber: 'DEC-42', items: 2, deliveryLocation: 'Warehouse, East' },
      { id: '2', poNumber: 'PO-2', items: 0, deliveryLocation: '' },
    ]);
  });

  it('stops the export when an order is missing', async () => {
    purchaseOrderClient.listPurchaseOrders.mockResolvedValueOnce({ purchaseOrders: [{ id: '1' }] });
    purchaseOrderClient.getPurchaseOrder.mockResolvedValueOnce({});
    await expect(fetchPurchaseOrderExport('', String, 'Unavailable')).rejects.toThrow(
      'Unavailable'
    );
  });

  it('fetches every purchase-order page', async () => {
    purchaseOrderClient.listPurchaseOrders
      .mockResolvedValueOnce({ purchaseOrders: [{ id: 'po-1' }], hasMore: true })
      .mockResolvedValueOnce({ purchaseOrders: [{ id: 'po-2' }], hasMore: false });

    const purchaseOrders = await fetchAllPurchaseOrders({ status: 'draft' });

    expect(purchaseOrders.map((order) => order.id)).toEqual(['po-1', 'po-2']);
    expect(purchaseOrderClient.listPurchaseOrders).toHaveBeenNthCalledWith(1, {
      status: 'draft',
      page: 1,
      pageSize: 100,
    });
    expect(purchaseOrderClient.listPurchaseOrders).toHaveBeenNthCalledWith(2, {
      status: 'draft',
      page: 2,
      pageSize: 100,
    });
  });
});
