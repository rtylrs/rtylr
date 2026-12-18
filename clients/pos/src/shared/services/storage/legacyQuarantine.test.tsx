import React from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import {
  LEGACY_QUARANTINE_KEY,
  LEGACY_UNKEYED_POS_KEYS,
  quarantineLegacyUnkeyedStorage,
  readLegacyQuarantine,
} from './legacyQuarantine';
import { LegacyQuarantineBanner } from '../../components/LegacyQuarantineBanner';
import { useEmployeeSessionStore } from '../../stores/employeeSessionStore';
import { useUserStore } from '../../stores/userStore';

describe('legacy unkeyed POS storage quarantine migration', () => {
  beforeEach(() => {
    localStorage.clear();
    useEmployeeSessionStore.setState({ employee: null, isActive: false, loading: false, error: null });
    useUserStore.setState({ effectiveAccess: null });
    vi.restoreAllMocks();
  });

  afterEach(() => {
    localStorage.clear();
  });

  it('moves unkeyed unsent items into quarantine with accurate totals, removes legacy keys, and never sends them', () => {
    const fetchSpy = vi.spyOn(globalThis, 'fetch');

    localStorage.setItem(
      'pos-offline-queue',
      JSON.stringify({
        state: {
          queue: [
            {
              id: 'oq_old1',
              order: { items: [{ name: 'Latte', quantity: 2, unitPrice: 5.5 }] },
              tender: { paymentMethod: 'cash', amountPaid: 11, localOrderId: 'loc-old1' },
              status: 'pending',
            },
          ],
        },
        version: 0,
      })
    );
    localStorage.setItem(
      'pos-cash-movement-queue',
      JSON.stringify({
        state: {
          queue: [
            {
              id: 'cm_old1',
              action: 'drop',
              payload: { branch_id: 1, session_id: 4, employee_id: 2, amount: 50, reason: 'Safe' },
              status: 'pending',
            },
          ],
        },
        version: 0,
      })
    );
    localStorage.setItem(
      'pos-session-close-queue',
      JSON.stringify({
        state: {
          queue: [
            {
              id: 'sc_old1',
              payload: { sessionId: 4, closingFloat: 150, expected: 150, variance: 0 },
              status: 'pending',
            },
          ],
        },
        version: 0,
      })
    );
    localStorage.setItem(
      'pos-held-orders',
      JSON.stringify({
        state: {
          orders: [
            {
              id: 'held_old1',
              label: 'Table 4',
              items: [{ id: '1', name: 'Croissant', price: 3.5, quantity: 2 }],
            },
          ],
        },
        version: 2,
      })
    );
    localStorage.setItem(
      'pos-active-cart',
      JSON.stringify({
        state: {
          items: [{ id: '2', name: 'Americano', price: 4, quantity: 1 }],
        },
        version: 1,
      })
    );
    localStorage.setItem('pos-settings', JSON.stringify({ state: { currency: 'USD' } }));
    localStorage.setItem('pos-cash-drawer', JSON.stringify({ state: { openingFloat: 100 } }));

    const record = quarantineLegacyUnkeyedStorage();

    expect(fetchSpy).not.toHaveBeenCalled();
    expect(record).not.toBeNull();
    expect(record?.summary).toEqual({
      ordersCount: 1,
      ordersTotal: 11,
      cashMovementsCount: 1,
      cashMovementsTotal: 50,
      sessionClosesCount: 1,
      sessionClosesTotal: 150,
      heldOrdersCount: 1,
      heldOrdersTotal: 7,
      cartItemsCount: 1,
      cartTotal: 4,
      totalItems: 5,
      totalAmount: 72,
    });

    // Every legacy unkeyed key was removed so it can never be silently hydrated or sent.
    for (const key of LEGACY_UNKEYED_POS_KEYS) {
      expect(localStorage.getItem(key)).toBeNull();
    }
    expect(localStorage.getItem(LEGACY_QUARANTINE_KEY)).not.toBeNull();

    // Re-running is idempotent and keeps the quarantined data intact.
    const secondRun = quarantineLegacyUnkeyedStorage();
    expect(secondRun?.summary.totalItems).toBe(5);
  });

  it('shows the quarantine banner only to managers and lets them export or discard', () => {
    localStorage.setItem(
      'pos-offline-queue',
      JSON.stringify({
        state: {
          queue: [
            {
              id: 'oq_1',
              order: { items: [{ name: 'Tea', quantity: 1, unitPrice: 8 }] },
              tender: { paymentMethod: 'cash', amountPaid: 8, localOrderId: 'loc-1' },
              status: 'pending',
            },
          ],
        },
      })
    );
    quarantineLegacyUnkeyedStorage();

    // Cashier must NOT see the manager quarantine controls.
    useEmployeeSessionStore.setState({
      isActive: true,
      employee: {
        id: '10',
        posUserId: '1',
        locationId: 1,
        name: 'Cashier',
        role: 'cashier',
        capabilities: {
          canVoid: false,
          canRefund: false,
          canOpenDrawer: false,
          canApplyDiscount: false,
          maxDiscountPct: 0,
        },
      },
    });
    const { rerender } = render(<LegacyQuarantineBanner />);
    expect(screen.queryByRole('region', { name: /quarantined pre-update/i })).toBeNull();

    // Manager sees counts, totals, Export JSON, and Discard.
    useEmployeeSessionStore.setState({
      isActive: true,
      employee: {
        id: '11',
        posUserId: '2',
        locationId: 1,
        name: 'Manager',
        role: 'manager',
        capabilities: {
          canVoid: true,
          canRefund: true,
          canOpenDrawer: true,
          canApplyDiscount: true,
          maxDiscountPct: 100,
        },
      },
    });
    rerender(<LegacyQuarantineBanner />);

    expect(screen.getByRole('region', { name: /quarantined pre-update/i })).toBeTruthy();
    expect(screen.getByText(/1 queued order/i)).toBeTruthy();

    // Export triggers download without removing quarantined items.
    const createObjectURL = vi.fn(() => 'blob:mock-quarantine');
    const revokeObjectURL = vi.fn();
    Object.defineProperty(URL, 'createObjectURL', { value: createObjectURL, configurable: true });
    Object.defineProperty(URL, 'revokeObjectURL', { value: revokeObjectURL, configurable: true });
    const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => undefined);

    fireEvent.click(screen.getByRole('button', { name: /export json/i }));
    expect(createObjectURL).toHaveBeenCalledOnce();
    expect(clickSpy).toHaveBeenCalledOnce();
    expect(readLegacyQuarantine()).not.toBeNull();

    // Discard opens confirmation modal and clears quarantine when confirmed.
    fireEvent.click(screen.getByRole('button', { name: /^discard$/i }));
    expect(screen.getByText(/discard quarantined items\?/i)).toBeTruthy();
    const discardButtons = screen.getAllByRole('button', { name: /^discard$/i });
    fireEvent.click(discardButtons[discardButtons.length - 1]);

    expect(readLegacyQuarantine()).toBeNull();
    expect(localStorage.getItem(LEGACY_QUARANTINE_KEY)).toBeNull();
    expect(screen.queryByRole('region', { name: /quarantined pre-update/i })).toBeNull();
  });
});
