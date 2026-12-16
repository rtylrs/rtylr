import { beforeEach, describe, expect, it, vi } from 'vitest';

const { listCategories } = vi.hoisted(() => ({ listCategories: vi.fn() }));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ listRegisterExpenseCategories: listCategories }),
}));

import { OPERATOR_TOKEN_HEADER } from '../services/api/operatorToken';
import { useEmployeeSessionStore } from './employeeSessionStore';
import { useExpenseCategoryStore } from './expenseCategoryStore';

const { getState, setState } = useExpenseCategoryStore;

describe('expenseCategoryStore', () => {
  beforeEach(() => {
    listCategories.mockReset();
    setState({ categories: [] });
    useEmployeeSessionStore.setState({ employee: { id: '7', name: 'Fadi', operatorToken: 'pin-token' } as never });
  });

  it('reads every page as the PIN employee', async () => {
    listCategories
      .mockResolvedValueOnce({ categories: [{ id: '1', name: 'Cleaning' }, { id: '2' }], hasMore: true })
      .mockResolvedValueOnce({ categories: [{ id: '3', name: 'Transport' }], hasMore: false });

    await getState().refresh(4);

    expect(getState().categories).toEqual([
      { id: '1', name: 'Cleaning' },
      { id: '3', name: 'Transport' },
    ]);
    expect(listCategories.mock.calls.map(([request]) => request)).toEqual([
      { locationId: '4', page: 1, pageSize: 200 },
      { locationId: '4', page: 2, pageSize: 200 },
    ]);
    expect(listCategories.mock.calls[0][1]).toEqual({ headers: { [OPERATOR_TOKEN_HEADER]: 'pin-token' } });
  });

  it('keeps the last list when the server cannot be reached', async () => {
    setState({ categories: [{ id: '1', name: 'Cleaning' }] });
    listCategories
      .mockResolvedValueOnce({ categories: [{ id: '9', name: 'New' }], hasMore: true })
      .mockRejectedValueOnce(new TypeError('Failed to fetch'));

    await expect(getState().refresh(4)).rejects.toThrow('Failed to fetch');
    expect(getState().categories).toEqual([{ id: '1', name: 'Cleaning' }]);
  });

  it('stops when a page says there is more but brings nothing', async () => {
    listCategories
      .mockResolvedValueOnce({ categories: [], hasMore: true })
      .mockResolvedValue({ categories: [], hasMore: false });
    await getState().refresh(4);
    expect(listCategories).toHaveBeenCalledTimes(1);
  });
});
