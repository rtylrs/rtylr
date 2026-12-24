import { useTillCurrencyStore } from '../../stores/tillCurrencyStore';
import { activeCloseScope } from '../../../features/close-session/closeIdentity';
import React from 'react';
import { signInForClose } from '../../../features/close-session/closeTestIdentity';
import { retrySessionClose } from '../../../features/close-session/sessionCloseQueueSync';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import {
  capturePinnedBusinessId,
  hasBusinessMismatch,
  resetBusinessContextForTests,
} from '@voxire/api';
import { clearTestBusinessToken, setTestBusinessToken } from '../../../test/tokenHelper';
import {
  hydratePosBusinessStores,
  hydratePosLocationStores,
  resetPosHydrationStateForTests,
} from './tenantHydration';
import { useUserStore } from '../../stores/userStore';
import { useCartStore } from '../../stores/cartStore';
import { useHeldOrdersStore } from '../../stores/heldOrdersStore';
import { useCashDrawerStore } from '../../stores/cashDrawerStore';
import { useReceiptsStore } from '../../stores/receiptsStore';
import { useGiftCardStore } from '../../stores/giftCardStore';
import { useSettingsStore } from '../../stores/settingsStore';
import { useTerminalContextStore } from '../../stores/terminalContextStore';
import { useOfflineQueueStore } from '../../stores/offlineQueueStore';
import { useCashMovementQueueStore } from '../../stores/cashMovementQueueStore';
import { useExpenseCategoryStore } from '../../stores/expenseCategoryStore';
import { useRegisterSupplierStore } from '../../stores/registerSupplierStore';
import { useReasonListStore } from '../../stores/reasonListStore';
import { useRegisterTypeStore } from '../../stores/registerTypeStore';
import { useSessionCloseQueueStore } from '../../stores/sessionCloseQueueStore';
import { useRegisterSessionStore } from '../../stores/registerSessionStore';
import { useEmployeeSessionStore } from '../../stores/employeeSessionStore';
import { syncPendingOfflineOrders } from '../../../features/offline-queue/offlineQueueSync';
import {
  syncCashMovementWithApi,
  syncPendingCashMovements,
} from '../../../features/cash-drop/cashMovementQueueSync';
import {
  syncCloseWithApi,
  syncPendingSessionCloses,
} from '../../../features/close-session/sessionCloseQueueSync';
import { processCashDrawerAction } from '../../../features/cash-drop/cashDrawerWorkflow';
import { checkTokenCookieBusinessMismatch } from '../../hooks/useTokenBusinessWatcher';
import { useMenuItems } from '../../../features/menu-items/useMenuItems';

describe('POS tenant and location state isolation (two businesses)', () => {
  beforeEach(() => {
    localStorage.clear();
    clearTestBusinessToken();
    resetBusinessContextForTests();
    resetPosHydrationStateForTests();
    useUserStore.setState({ userId: null, businessId: null });
    useCartStore.getState().clearCart();
    useHeldOrdersStore.setState({ orders: [] });
    useCashDrawerStore.setState({ sessionId: null, openingFloat: 0, movements: [], opened: false });
    useReceiptsStore.setState({ receipts: [] });
    useGiftCardStore.setState({ cards: [] });
    useSettingsStore.getState().reset();
    useTerminalContextStore.setState({ businessId: null, locationId: null, terminalId: null });
    useOfflineQueueStore.setState({ queue: [], online: true });
    useCashMovementQueueStore.setState({ queue: [] });
    useSessionCloseQueueStore.setState({ queue: [], receipts: [] });
    useRegisterSessionStore.setState({ status: 'unknown', activeSession: null });
    useEmployeeSessionStore.setState({ employee: null, isActive: false, loading: false, error: null });
    vi.restoreAllMocks();
  });

  afterEach(() => {
    localStorage.clear();
    clearTestBusinessToken();
    resetBusinessContextForTests();
    resetPosHydrationStateForTests();
  });

  it('isolates persisted stores across Business A, Business B, and different locations', async () => {
    // --- Business A (101), Location 10 ---
    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    useTerminalContextStore.getState().setTerminalContext(10, 1, '101');
    await hydratePosLocationStores('101', 10);

    useSettingsStore.getState().setBusiness({ name: 'Roastery A' });
    useGiftCardStore.getState().issue({ code: 'GC-A-1', balance: 50 });
    useCartStore.getState().addItem({ productId: 1, name: 'Espresso A', unitPrice: 4.5 });
    useHeldOrdersStore.getState().hold({
      label: 'Table A1',
      items: [{ id: '1', productId: 1, name: 'Espresso A', price: 4.5, quantity: 1 }],
    });
    useCashDrawerStore.getState().openDrawer(100);
    useReceiptsStore.getState().add({
      id: 'rcpt-a1',
      orderId: 'ord-a1',
      total: 4.5,
      printedAt: '2026-12-09T10:00:00Z',
      items: [{ name: 'Espresso A', qty: 1, price: 4.5 }],
      payments: [{ id: 'p1', method: 'cash', amount: 4.5, createdAt: '2026-12-09T10:00:00Z' }],
    });

    // Verify all keys in localStorage are scoped, with zero unkeyed keys written.
    expect(localStorage.getItem('pos-active-cart')).toBeNull();
    expect(localStorage.getItem('pos-held-orders')).toBeNull();
    expect(localStorage.getItem('pos-cash-drawer')).toBeNull();
    expect(localStorage.getItem('pos-receipts')).toBeNull();
    expect(localStorage.getItem('pos-settings')).toBeNull();
    expect(localStorage.getItem('pos-active-cart:101:10')).not.toBeNull();
    expect(localStorage.getItem('pos-settings:101')).not.toBeNull();

    // --- Same Business A (101), switch to Location 20 ---
    useTerminalContextStore.getState().setTerminalContext(20, 2, '101');
    await hydratePosLocationStores('101', 20);

    expect(useCartStore.getState().items).toEqual([]);
    expect(useHeldOrdersStore.getState().orders).toEqual([]);
    expect(useCashDrawerStore.getState().openingFloat).toBe(0);
    expect(useReceiptsStore.getState().receipts).toEqual([]);
    // Business-scoped settings stay intact for Business A.
    expect(useSettingsStore.getState().business.name).toBe('Roastery A');

    // --- Switch to Business B (202), Location 10 ---
    setTestBusinessToken(202);
    await hydratePosBusinessStores('202');
    useTerminalContextStore.getState().setTerminalContext(10, 3, '202');
    await hydratePosLocationStores('202', 10);

    expect(useSettingsStore.getState().business.name).not.toBe('Roastery A');
    expect(useGiftCardStore.getState().cards).toEqual([]);
    expect(useCartStore.getState().items).toEqual([]);
    expect(useHeldOrdersStore.getState().orders).toEqual([]);
    expect(useCashDrawerStore.getState().openingFloat).toBe(0);
    expect(useReceiptsStore.getState().receipts).toEqual([]);

    // Write Business B data and verify Business A's stored state is untouched.
    useCartStore.getState().addItem({ productId: 99, name: 'Matcha B', unitPrice: 6 });
    expect(localStorage.getItem('pos-active-cart:202:10')).toContain('Matcha B');
    expect(localStorage.getItem('pos-active-cart:101:10')).toContain('Espresso A');

    // --- Return to Business A (101), Location 10: original state is intact ---
    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    useTerminalContextStore.getState().setTerminalContext(10, 1, '101');
    await hydratePosLocationStores('101', 10);

    expect(useSettingsStore.getState().business.name).toBe('Roastery A');
    expect(useGiftCardStore.getState().cards.map((c) => c.code)).toEqual(['GC-A-1']);
    expect(useCartStore.getState().items.map((i) => i.name)).toEqual(['Espresso A']);
    expect(useHeldOrdersStore.getState().orders.map((o) => o.label)).toEqual(['Table A1']);
    expect(useCashDrawerStore.getState().openingFloat).toBe(100);
    expect(useReceiptsStore.getState().receipts.map((r) => r.id)).toEqual(['rcpt-a1']);
  });

  it('clears drawer evidence before merging a legacy drawer for another business', async () => {
    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    signInForClose(77);
    await hydratePosLocationStores('101', 4);
    useCashDrawerStore.setState({
      sessionId: 77, scope: activeCloseScope() ?? undefined, openedAt: '2026-10-21T12:00:00Z',
      openingFloat: 199, cashReadable: true, opened: true,
    });
    useTillCurrencyStore.setState({ drawerCurrency: 'KWD' });
    setTestBusinessToken(202);
    localStorage.setItem('pos-cash-drawer:202:4', JSON.stringify({
      version: 0, state: { sessionId: 77, openingFloat: 22, opened: true, movements: [] },
    }));
    await hydratePosBusinessStores('202');
    signInForClose(77, '8', 1, 202);
    await hydratePosLocationStores('202', 4);
    expect(useCashDrawerStore.getState()).toMatchObject({
      scope: undefined, openedAt: undefined, openingFloat: 22, cashReadable: false,
    });
    expect(useTillCurrencyStore.getState().drawerCurrency).toBeNull();
  });

  it('keeps the expense categories of each business to itself and reads them back offline', async () => {
    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    useExpenseCategoryStore.setState({ categories: [{ id: '31', name: 'Cleaning A' }] });

    setTestBusinessToken(202);
    await hydratePosBusinessStores('202');
    expect(useExpenseCategoryStore.getState().categories).toEqual([]);

    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    expect(useExpenseCategoryStore.getState().categories).toEqual([{ id: '31', name: 'Cleaning A' }]);
  });

  it('keeps the suppliers of each business to itself and reads them back offline', async () => {
    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    useRegisterSupplierStore.setState({ suppliers: [{ id: '5', name: 'Dairy A', phone: '' }] });

    setTestBusinessToken(202);
    await hydratePosBusinessStores('202');
    expect(useRegisterSupplierStore.getState().suppliers).toEqual([]);

    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    expect(useRegisterSupplierStore.getState().suppliers).toEqual([{ id: '5', name: 'Dairy A', phone: '' }]);
  });

  it('isolates queued closes, receipts and late answers by business', async () => {
    const store = useSessionCloseQueueStore;
    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    signInForClose(77);
    const payload = { sessionId: 77, closingFloat: 150, expected: 150, variance: 0 };
    const first = store.getState().enqueue(payload);
    const current = () => Response.json({ has_open_session: false });
    const replay = () => Response.json({ message: 'Session closed successfully', replayed: true });
    const fetch = vi.spyOn(globalThis, 'fetch')
      .mockRejectedValue(new Error('Unexpected request'))
      .mockResolvedValueOnce(current())
      .mockResolvedValueOnce(replay());
    expect(await retrySessionClose(first.id)).toBe(true);
    const late = store.getState().enqueue(payload);
    let release!: (response: Response) => void;
    fetch.mockResolvedValueOnce(current()).mockImplementationOnce(() => new Promise<Response>((resolve) => { release = resolve; }));
    const pending = retrySessionClose(late.id);
    await waitFor(() => expect(fetch).toHaveBeenCalledTimes(4));
    setTestBusinessToken(102);
    await hydratePosBusinessStores('102');
    signInForClose(77, '8', 1, 102);
    release(replay());
    expect(await pending).toBe(false);
    expect(store.getState().receipts).toEqual([]);
    expect(store.getState().queue).toEqual([]);

    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    expect(store.getState().receipts).toMatchObject([{ id: first.id }]);
    expect(store.getState().queue).toMatchObject([{ id: late.id }]);
  });

  it('keeps the reason lists of each business to itself and reads them back offline', async () => {
    const list = { kind: 'cash', version: 1, builtIn: [], reasons: [{ code: '', label: 'Bank run A' }] };
    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    useReasonListStore.getState().keep('101', 'cash', list);

    setTestBusinessToken(202);
    await hydratePosBusinessStores('202');
    expect(useReasonListStore.getState()).toMatchObject({ businessId: null, lists: {} });

    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    expect(useReasonListStore.getState()).toMatchObject({ businessId: '101', lists: { cash: list } });
  });

  it('keeps the Register types of each business to itself and reads them back offline', async () => {
    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    useRegisterTypeStore.getState().keep('101', ['drop']);

    setTestBusinessToken(202);
    await hydratePosBusinessStores('202');
    expect(useRegisterTypeStore.getState()).toMatchObject({ businessId: null, enabled: null });

    setTestBusinessToken(101);
    await hydratePosBusinessStores('101');
    expect(useRegisterTypeStore.getState()).toMatchObject({ businessId: '101', enabled: ['drop'] });
  });

  it('records business, location, session, and user on queued items and refuses to drain before token business is known', async () => {
    setTestBusinessToken(101, 42);
    useTerminalContextStore.setState({ businessId: '101', locationId: 10, terminalId: 2 });
    useRegisterSessionStore.setState({
      status: 'open',
      activeSession: { id: 77, openingFloat: 100 },
    });
    useEmployeeSessionStore.setState({
      isActive: true,
      employee: {
        id: '42',
        posUserId: '5',
        locationId: 10,
        name: 'Amina',
        role: 'cashier',
        capabilities: {
          canVoid: false,
          canRefund: false,
          canOpenDrawer: true,
          canApplyDiscount: false,
          maxDiscountPct: 0,
        },
      },
    });

    const queuedOrder = useOfflineQueueStore.getState().enqueue(
      {
        sessionId: '77',
        locationId: '10',
        type: 'takeaway',
        paymentMethod: 'cash',
        items: [{ menuItemId: '1', name: 'Coffee', quantity: 1, unitPrice: 5 }],
      },
      { tender: { paymentMethod: 'cash', amountPaid: 5, localOrderId: 'loc-1' }, idempotencyKey: 'k1' }
    );
    expect(queuedOrder).toMatchObject({
      businessId: '101',
      locationId: 10,
      sessionId: 77,
      userId: '42',
    });

    const queuedMovement = useCashMovementQueueStore.getState().enqueue({
      action: 'drop',
      payload: { branch_id: 10, terminal_id: 2, session_id: 77, employee_id: 42, amount: 30, reason: 'Safe' },
    });
    expect(queuedMovement).toMatchObject({
      businessId: '101',
      locationId: 10,
      sessionId: 77,
      userId: '42',
    });

    const queuedClose = useSessionCloseQueueStore.getState().enqueue({
      sessionId: 77,
      closingFloat: 120,
      expected: 120,
      variance: 0,
    });
    expect(queuedClose).toMatchObject({
      businessId: '101',
      locationId: 10,
      sessionId: 77,
      userId: '42',
    });

    // Clear token cookie so token business is unknown -> drains must not send anything.
    clearTestBusinessToken();
    const orderSync = vi.fn();
    const moveSync = vi.fn();
    const closeSync = vi.fn();

    expect(await syncPendingOfflineOrders(orderSync)).toEqual({ attempted: 0, synced: 0, failed: 0 });
    expect(await syncPendingCashMovements(moveSync)).toEqual({ attempted: 0, synced: 0, failed: 0 });
    expect(await syncPendingSessionCloses(closeSync)).toEqual({ attempted: 0, synced: 0, failed: 0 });
    expect(orderSync).not.toHaveBeenCalled();
    expect(moveSync).not.toHaveBeenCalled();
    expect(closeSync).not.toHaveBeenCalled();

    // All records remain untouched.
    expect(useOfflineQueueStore.getState().queue).toHaveLength(1);
    expect(useCashMovementQueueStore.getState().queue).toHaveLength(1);
    expect(useSessionCloseQueueStore.getState().queue).toHaveLength(1);
  });

  it('never re-binds a queued cash movement with session_id 0 or a queued close without sessionId', async () => {
    const fetchSpy = vi.spyOn(globalThis, 'fetch');

    await expect(
      syncCashMovementWithApi(
        'drop',
        { branch_id: 10, terminal_id: 2, session_id: 0, employee_id: 1, amount: 20, reason: 'drop' },
        '101'
      )
    ).rejects.toThrow(/register session ID/i);

    await expect(
      syncCloseWithApi({ closingFloat: 100, expected: 100, variance: 0 }, '101')
    ).rejects.toThrow(/register session ID/i);

    // Offline cash drop without any known open session refuses to queue session_id: 0.
    const enqueueMovement = vi.fn();
    await expect(
      processCashDrawerAction({
        action: 'drop',
        amountInput: '20',
        reason: 'Safe',
        drawer: { openDrawer: vi.fn(), cashDrop: vi.fn(), paidOut: vi.fn(), paidIn: vi.fn() },
        context: {
          branchId: 10,
          terminalId: 2,
          employeeId: 1,
          activeSessionId: null,
          resolveSessionId: async () => {
            throw new Error('Failed to fetch');
          },
        },
        syncMovement: vi.fn(),
        enqueueMovement,
      })
    ).rejects.toThrow(/No open register session/i);
    expect(enqueueMovement).not.toHaveBeenCalled();
    expect(fetchSpy).not.toHaveBeenCalled();
  });

  it('treats a null stored businessId as a change in terminalContextStore and detects cookie swaps', () => {
    useTerminalContextStore.setState({ businessId: null, locationId: 5, terminalId: 8 });
    const switched = useTerminalContextStore.getState().syncBusinessContext('202');

    expect(switched).toBe(true);
    expect(useTerminalContextStore.getState()).toMatchObject({
      businessId: '202',
      locationId: null,
      terminalId: null,
    });

    const tokenA = setTestBusinessToken(101);
    capturePinnedBusinessId(tokenA);
    expect(checkTokenCookieBusinessMismatch()).toBe(false);
    expect(hasBusinessMismatch()).toBe(false);

    // Another tab switches cookie to Business B -> triggers mismatch immediately.
    setTestBusinessToken(202);
    expect(checkTokenCookieBusinessMismatch()).toBe(true);
    expect(hasBusinessMismatch()).toBe(true);

    // Clearing the cookie (sign-out in another tab) also triggers mismatch.
    resetBusinessContextForTests();
    const tokenA2 = setTestBusinessToken(101);
    capturePinnedBusinessId(tokenA2);
    document.cookie = 'token=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; path=/';
    expect(checkTokenCookieBusinessMismatch()).toBe(true);
    expect(hasBusinessMismatch()).toBe(true);
  });

  it('scopes React Query cache keys by business and location so Business A catalogue never serves Business B', async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const wrapper = ({ children }: { children: React.ReactNode }) =>
      React.createElement(QueryClientProvider, { client: queryClient }, children);

    let callCount = 0;
    vi.spyOn(globalThis, 'fetch').mockImplementation(async () => {
      callCount += 1;
      const name = callCount === 1 ? 'Item From Business A' : 'Item From Business B';
      return new Response(
        JSON.stringify({ items: [{ id: String(callCount), name, price: 5, category: 'Drinks' }] }),
        { status: 200, headers: { 'Content-Type': 'application/json' } }
      );
    });

    setTestBusinessToken(101);
    useTerminalContextStore.setState({ businessId: '101', locationId: 10, terminalId: 1 });
    const hookA = renderHook(() => useMenuItems(), { wrapper });
    await waitFor(() => expect(hookA.result.current.items).toHaveLength(1));
    expect(hookA.result.current.items[0].name).toBe('Item From Business A');

    // Switch to Business B in the same QueryClient: must NOT serve Business A's cached items.
    setTestBusinessToken(202);
    useTerminalContextStore.setState({ businessId: '202', locationId: 10, terminalId: 2 });
    const hookB = renderHook(() => useMenuItems(), { wrapper });
    await waitFor(() => expect(hookB.result.current.items).toHaveLength(1));
    expect(hookB.result.current.items[0].name).toBe('Item From Business B');
    expect(callCount).toBe(2);
  });
});
