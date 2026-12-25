import { renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { useEmployeeSessionStore } from '../stores/employeeSessionStore';
import { useCapabilities } from './useCapabilities';

function signIn(canApplyDiscount: boolean, maxDiscountPct: number) {
  useEmployeeSessionStore.setState({
    isActive: true,
    employee: {
      id: '8',
      posUserId: '70',
      locationId: 4,
      name: 'Sara',
      role: 'cashier',
      capabilities: { canVoid: false, canRefund: false, canOpenDrawer: false, canApplyDiscount, maxDiscountPct },
    },
  });
}

afterEach(() => useEmployeeSessionStore.setState({ isActive: false, employee: null }));

describe('useCapabilities', () => {
  it('reads a discount limit of 0 as no discounts, not as no limit', () => {
    signIn(true, 0);
    const zero = renderHook(() => useCapabilities()).result.current;
    expect(zero.canApplyDiscount).toBe(false);
    expect(zero.discountLimitZero).toBe(true);

    signIn(true, 15);
    const some = renderHook(() => useCapabilities()).result.current;
    expect(some.canApplyDiscount).toBe(true);
    expect(some.discountLimitZero).toBe(false);
    expect(some.maxDiscountPct).toBe(15);
  });

  it('keeps discounts off when they are switched off, whatever the limit', () => {
    signIn(false, 20);
    const off = renderHook(() => useCapabilities()).result.current;
    expect(off.canApplyDiscount).toBe(false);
    expect(off.discountLimitZero).toBe(false);
  });
});
