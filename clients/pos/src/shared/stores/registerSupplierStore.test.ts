import { beforeEach, describe, expect, it, vi } from 'vitest';

const { listSuppliers } = vi.hoisted(() => ({ listSuppliers: vi.fn() }));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ listRegisterSuppliers: listSuppliers }),
}));

import { OPERATOR_TOKEN_HEADER } from '../services/api/operatorToken';
import { useEmployeeSessionStore } from './employeeSessionStore';
import {
  matchSuppliers,
  supplierWithPhone,
  useRegisterSupplierStore,
} from './registerSupplierStore';

const { getState, setState } = useRegisterSupplierStore;

describe('registerSupplierStore', () => {
  beforeEach(() => {
    listSuppliers.mockReset();
    setState({ suppliers: [] });
    useEmployeeSessionStore.setState({ employee: { id: '7', name: 'Fadi', operatorToken: 'pin-token' } as never });
  });

  it('reads every page as the PIN employee', async () => {
    listSuppliers
      .mockResolvedValueOnce({
        suppliers: [{ id: '1', name: 'Abu Ali Dairy', phone: '03 111' }, { id: '2' }],
        hasMore: true,
      })
      .mockResolvedValueOnce({ suppliers: [{ id: '3', name: 'Bekaa Bakery' }], hasMore: false });

    await getState().refresh(4);

    expect(getState().suppliers).toEqual([
      { id: '1', name: 'Abu Ali Dairy', phone: '03 111' },
      { id: '3', name: 'Bekaa Bakery', phone: '' },
    ]);
    expect(listSuppliers.mock.calls.map(([request]) => request)).toEqual([
      { locationId: '4', page: 1, pageSize: 100 },
      { locationId: '4', page: 2, pageSize: 100 },
    ]);
    expect(listSuppliers.mock.calls[0][1]).toEqual({ headers: { [OPERATOR_TOKEN_HEADER]: 'pin-token' } });
  });

  it('keeps the last list when the server cannot be reached, so the till still offers it offline', async () => {
    setState({ suppliers: [{ id: '1', name: 'Abu Ali Dairy', phone: '' }] });
    listSuppliers
      .mockResolvedValueOnce({ suppliers: [{ id: '9', name: 'New' }], hasMore: true })
      .mockRejectedValueOnce(new TypeError('Failed to fetch'));

    await expect(getState().refresh(4)).rejects.toThrow('Failed to fetch');
    expect(getState().suppliers).toEqual([{ id: '1', name: 'Abu Ali Dairy', phone: '' }]);
  });

  it('stops when a page says there is more but brings nothing', async () => {
    listSuppliers
      .mockResolvedValueOnce({ suppliers: [], hasMore: true })
      .mockResolvedValue({ suppliers: [], hasMore: false });
    await getState().refresh(4);
    expect(listSuppliers).toHaveBeenCalledTimes(1);
  });

  it('matches part of a name or phone, letter case and spacing ignored', () => {
    const suppliers = [
      { id: '1', name: 'Abu Ali Dairy', phone: '03 111 222' },
      { id: '2', name: 'Bekaa Bakery', phone: '' },
      { id: '3', name: 'ALI  Hardware', phone: '' },
    ];
    expect(matchSuppliers(suppliers, '  ali ').map((s) => s.id)).toEqual(['1', '3']);
    expect(matchSuppliers(suppliers, 'ali hardware').map((s) => s.id)).toEqual(['3']);
    expect(matchSuppliers(suppliers, '111').map((s) => s.id)).toEqual(['1']);
    expect(matchSuppliers(suppliers, '').map((s) => s.id)).toEqual(['1', '2', '3']);
  });

  it('matches a phone typed without the spaces or punctuation it was stored with', () => {
    const suppliers = [
      { id: '1', name: 'Abu Ali Dairy', phone: '03 111 222' },
      { id: '2', name: 'Bekaa Bakery', phone: '+961 (71) 555-444' },
    ];
    expect(matchSuppliers(suppliers, '03111222').map((s) => s.id)).toEqual(['1']);
    expect(matchSuppliers(suppliers, '03-111-222').map((s) => s.id)).toEqual(['1']);
    expect(matchSuppliers(suppliers, '71555').map((s) => s.id)).toEqual(['2']);
    expect(supplierWithPhone(suppliers, '03111222')?.id).toBe('1');
    expect(supplierWithPhone(suppliers, '961 71 555 444')?.id).toBe('2');
    expect(supplierWithPhone(suppliers, '0311')).toBeNull();
    expect(supplierWithPhone(suppliers, 'Abu Ali Dairy')).toBeNull();
  });
});
