import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({ verifyPOSUserPIN: vi.fn() }),
}));

import { useEmployeeSessionStore, type Employee } from '../stores/employeeSessionStore';
import { useTerminalContextStore } from '../stores/terminalContextStore';
import { usePinSignInExpiry } from './usePinSignInExpiry';

const signedIn = (operatorTokenExpiresAt: string | null): Employee => ({
  id: '42',
  posUserId: '7',
  locationId: 3,
  name: 'Alice',
  role: 'cashier',
  capabilities: {
    canVoid: false,
    canRefund: false,
    canOpenDrawer: false,
    canApplyDiscount: false,
    maxDiscountPct: 0,
  },
  operatorToken: operatorTokenExpiresAt ? 'signed.employee.token' : null,
  operatorTokenExpiresAt,
});

beforeEach(() => {
  useTerminalContextStore.setState({ locationId: 3 });
  vi.useFakeTimers();
  vi.setSystemTime(new Date('2026-12-12T08:00:00Z'));
});

afterEach(() => {
  vi.useRealTimers();
});

describe('usePinSignInExpiry', () => {
  it('returns to the PIN screen when the sign-in expires', () => {
    useEmployeeSessionStore.setState({
      employee: signedIn('2026-12-12T20:00:00Z'),
      isActive: true,
    });
    renderHook(() => usePinSignInExpiry());

    vi.advanceTimersByTime(12 * 60 * 60 * 1000 - 1);
    expect(useEmployeeSessionStore.getState().isActive).toBe(true);

    vi.advanceTimersByTime(1);
    expect(useEmployeeSessionStore.getState().isActive).toBe(false);
    expect(useEmployeeSessionStore.getState().employee).toBeNull();
  });

  it('signs out at once a sign-in restored after it expired', () => {
    useEmployeeSessionStore.setState({
      employee: signedIn('2026-12-12T07:59:00Z'),
      isActive: true,
    });
    renderHook(() => usePinSignInExpiry());

    expect(useEmployeeSessionStore.getState().isActive).toBe(false);
  });

  it('signs out immediately when the operator token is missing', () => {
    useEmployeeSessionStore.setState({ employee: signedIn(null), isActive: true });
    renderHook(() => usePinSignInExpiry());

    expect(useEmployeeSessionStore.getState().isActive).toBe(false);
  });

  it('signs out when the till is moved to another location', () => {
    useEmployeeSessionStore.setState({
      employee: signedIn('2026-12-12T20:00:00Z'),
      isActive: true,
    });
    renderHook(() => usePinSignInExpiry());
    expect(useEmployeeSessionStore.getState().isActive).toBe(true);

    act(() => useTerminalContextStore.setState({ locationId: null }));
    expect(useEmployeeSessionStore.getState().isActive).toBe(true);

    act(() => useTerminalContextStore.setState({ locationId: 9 }));
    expect(useEmployeeSessionStore.getState().isActive).toBe(false);
    expect(useEmployeeSessionStore.getState().employee).toBeNull();
  });
});
