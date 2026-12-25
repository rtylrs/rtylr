import { beforeEach, describe, expect, it, vi } from 'vitest';

const { listProducts } = vi.hoisted(() => ({ listProducts: vi.fn() }));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ listRegisterProducts: listProducts }),
}));

import { OPERATOR_TOKEN_HEADER } from '../services/api/operatorToken';
import { useEmployeeSessionStore } from './employeeSessionStore';
import { matchProducts, useRegisterProductStore } from './registerProductStore';

const { getState, setState } = useRegisterProductStore;

describe('registerProductStore', () => {
  beforeEach(() => {
    listProducts.mockReset();
    setState({ products: [] });
    useEmployeeSessionStore.setState({ employee: { id: '7', name: 'Fadi', operatorToken: 'pin-token' } as never });
  });

  it('reads every page as the PIN employee', async () => {
    listProducts
      .mockResolvedValueOnce({
        products: [{ id: '51', name: 'Milk', sku: 'MLK', unit: 'l', isSupply: true }, { id: '52' }],
        hasMore: true,
      })
      .mockResolvedValueOnce({ products: [{ id: '53', name: 'Cups' }], hasMore: false });

    await getState().refresh(4);

    expect(getState().products).toEqual([
      { id: '51', name: 'Milk', sku: 'MLK', unit: 'l' },
      { id: '53', name: 'Cups', sku: '', unit: '' },
    ]);
    expect(listProducts.mock.calls.map(([request]) => request)).toEqual([
      { locationId: '4', page: 1, pageSize: 100 },
      { locationId: '4', page: 2, pageSize: 100 },
    ]);
    expect(listProducts.mock.calls[0][1]).toEqual({ headers: { [OPERATOR_TOKEN_HEADER]: 'pin-token' } });
  });

  it('keeps the last list when the server cannot be reached, so the till still offers it offline', async () => {
    setState({ products: [{ id: '51', name: 'Milk', sku: '', unit: 'l' }] });
    listProducts
      .mockResolvedValueOnce({ products: [{ id: '9', name: 'New' }], hasMore: true })
      .mockRejectedValueOnce(new TypeError('Failed to fetch'));

    await expect(getState().refresh(4)).rejects.toThrow('Failed to fetch');
    expect(getState().products).toEqual([{ id: '51', name: 'Milk', sku: '', unit: 'l' }]);
  });

  it('stops when a page says there is more but brings nothing', async () => {
    listProducts.mockResolvedValueOnce({ products: [], hasMore: true });
    await getState().refresh(4);
    expect(listProducts).toHaveBeenCalledTimes(1);
  });

  it('matches by name or SKU, letter case and spacing ignored, and lists nothing before typing', () => {
    const products = [
      { id: '51', name: 'Full  Cream Milk', sku: 'MLK-1', unit: 'l' },
      { id: '53', name: 'Paper Cups', sku: '', unit: 'pcs' },
    ];
    expect(matchProducts(products, 'full cream').map((p) => p.id)).toEqual(['51']);
    expect(matchProducts(products, 'mlk').map((p) => p.id)).toEqual(['51']);
    expect(matchProducts(products, 'CUPS').map((p) => p.id)).toEqual(['53']);
    expect(matchProducts(products, '  ')).toEqual([]);
  });
});
