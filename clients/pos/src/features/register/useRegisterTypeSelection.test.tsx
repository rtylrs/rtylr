import React from 'react';
import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider, onlineManager } from '@tanstack/react-query';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { scope, getRegisterTypes } = vi.hoisted(() => ({
  scope: { businessId: '1' as string | null, locationId: 4 as number | null },
  getRegisterTypes: vi.fn(),
}));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ getRegisterTypes }),
  resolveTenantBusinessId: () => scope.businessId,
}));
vi.mock('../../shared/hooks/usePosQueryScope', () => ({
  usePosQueryScope: () => ({ businessId: scope.businessId, locationId: scope.locationId }),
}));

import { useEmployeeSessionStore, type Employee } from '../../shared/stores/employeeSessionStore';
import { useRegisterTypeStore } from '../../shared/stores/registerTypeStore';
import { useRegisterTypeSelection } from './useRegisterTypeSelection';

/** A till that has just started: nothing read yet, only what it kept. */
function freshTill(): React.FC<{ children: React.ReactNode }> {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return ({ children }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>;
}

function signInEmployee(token: string | null): void {
  const employee: Employee = {
    id: '7',
    posUserId: '70',
    locationId: 4,
    name: 'Rana',
    role: 'cashier',
    capabilities: {
      canVoid: false,
      canRefund: false,
      canOpenDrawer: true,
      canApplyDiscount: false,
      maxDiscountPct: 0,
    },
    operatorToken: token,
  };
  useEmployeeSessionStore.setState({ employee: token ? employee : null });
}

describe('useRegisterTypeSelection', () => {
  beforeEach(() => {
    getRegisterTypes.mockReset();
    scope.businessId = '1';
    scope.locationId = 4;
    signInEmployee('signed.employee.token');
    useRegisterTypeStore.setState({ businessId: null, enabled: null });
  });

  afterEach(() => {
    cleanup();
    onlineManager.setOnline(true);
  });

  it("reads the business's choice as the PIN employee, at this location", async () => {
    getRegisterTypes.mockResolvedValue({ enabledTypes: ['drop'] });
    const { result } = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });

    expect(result.current).toMatchObject({ enabled: undefined, loading: true });
    await waitFor(() => expect(result.current.enabled).toEqual(['drop']));
    expect(result.current.loading).toBe(false);
    expect(getRegisterTypes).toHaveBeenCalledWith(
      { locationId: '4' },
      { headers: { 'X-POS-Operator-Token': 'signed.employee.token' } }
    );
  });

  it('keeps an empty choice as every type off', async () => {
    getRegisterTypes.mockResolvedValue({ enabledTypes: [] });
    const { result } = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });
    await waitFor(() => expect(result.current.enabled).toEqual([]));
  });

  it('still uses the choice when the till starts again offline, for that business only', async () => {
    getRegisterTypes.mockResolvedValue({ enabledTypes: ['expense', 'drop'] });
    const online = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });
    await waitFor(() => expect(online.result.current.enabled).toEqual(['expense', 'drop']));
    online.unmount();

    onlineManager.setOnline(false);
    const offline = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });
    expect(offline.result.current).toMatchObject({ enabled: ['expense', 'drop'], loading: false });

    scope.businessId = '2';
    offline.rerender();
    expect(offline.result.current).toMatchObject({ enabled: undefined, loading: false });
  });

  it('does not wait when an offline till never read the choice', () => {
    onlineManager.setOnline(false);
    const { result } = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });
    expect(result.current).toMatchObject({ enabled: undefined, loading: false });
  });

  it('does not keep an answer that comes back after the till changed business', async () => {
    let answer: (value: unknown) => void = () => undefined;
    getRegisterTypes.mockReturnValueOnce(
      new Promise((resolve) => {
        answer = resolve;
      })
    );
    getRegisterTypes.mockResolvedValue({ enabledTypes: ['swap'] });
    const { result, rerender } = renderHook(() => useRegisterTypeSelection(), {
      wrapper: freshTill(),
    });
    scope.businessId = '2';
    rerender();
    answer({ enabledTypes: ['drop'] });

    await waitFor(() => expect(result.current.enabled).toEqual(['swap']));
    expect(useRegisterTypeStore.getState()).toMatchObject({ businessId: '2', enabled: ['swap'] });
  });

  it('offers no type when the answer leaves the list out', async () => {
    getRegisterTypes.mockResolvedValue({});
    const { result } = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });
    await waitFor(() => expect(result.current.failed).toBe(true));
    expect(result.current).toMatchObject({ enabled: undefined, loading: false });
    expect(useRegisterTypeStore.getState().enabled).toBeNull();
  });

  it.each([500, 403, 401])(
    'offers no type when the server answers %i and nothing was kept',
    async (statusCode) => {
      getRegisterTypes.mockRejectedValue(Object.assign(new Error('refused'), { statusCode }));
      const { result } = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });
      await waitFor(() => expect(result.current.failed).toBe(true));
      expect(result.current).toMatchObject({ enabled: undefined, loading: false });
    }
  );

  it('keeps the kept choice when the server fails', async () => {
    useRegisterTypeStore.setState({ businessId: '1', enabled: ['drop'] });
    getRegisterTypes.mockRejectedValue(Object.assign(new Error('down'), { statusCode: 500 }));
    const { result } = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });
    await waitFor(() => expect(getRegisterTypes).toHaveBeenCalled());
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current).toMatchObject({ enabled: ['drop'], failed: false });
  });

  it('offers every type when the server does not have the setting yet', async () => {
    getRegisterTypes.mockRejectedValue(Object.assign(new Error('not found'), { statusCode: 404 }));
    const { result } = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current).toMatchObject({ enabled: undefined, failed: false });
  });

  it('offers every type when no answer comes back at all', async () => {
    getRegisterTypes.mockRejectedValue(new TypeError('Failed to fetch'));
    const { result } = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current).toMatchObject({ enabled: undefined, failed: false });
  });

  it('reads the choice again on retry', async () => {
    getRegisterTypes.mockRejectedValueOnce(Object.assign(new Error('down'), { statusCode: 500 }));
    getRegisterTypes.mockResolvedValue({ enabledTypes: ['cash_in'] });
    const { result } = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });
    await waitFor(() => expect(result.current.failed).toBe(true));

    act(() => result.current.retry());
    await waitFor(() => expect(result.current.enabled).toEqual(['cash_in']));
    expect(result.current.failed).toBe(false);
  });

  it('does not ask before someone signs in with a PIN', () => {
    signInEmployee(null);
    const { result } = renderHook(() => useRegisterTypeSelection(), { wrapper: freshTill() });
    expect(getRegisterTypes).not.toHaveBeenCalled();
    expect(result.current).toMatchObject({ enabled: undefined, loading: false });
  });
});
