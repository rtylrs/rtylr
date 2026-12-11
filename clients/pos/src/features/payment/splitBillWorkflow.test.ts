import { describe, expect, it, vi } from 'vitest';
import {
  buildSplitBillRequest,
  confirmSplitBillOrder,
  mapCartLinesToServerItemIds,
  parseSplitTicketsRouteState,
} from './splitBillWorkflow';
import { UnresolvedPriceError } from './unresolvedPriceError';
import type { CartItem } from '../../shared/stores/cartStore';

const item = (id: string): CartItem =>
  ({
    id,
    lineId: id,
    productId: 10,
    name: `Item ${id}`,
    unitPrice: 5,
    price: 5,
    quantity: 1,
    modifiers: [],
    discountPct: 0,
    discountAmount: 0,
    taxRate: 0,
    status: 'pending',
  }) satisfies CartItem;

describe('splitBillWorkflow', () => {
  it('builds a server split request from valid synced order item IDs', () => {
    expect(
      buildSplitBillRequest({
        routeOrderId: '7',
        serverOrderId: null,
        seats: 2,
        items: [item('11'), item('12')],
        assignments: { '11': 0, '12': 1 },
      }),
    ).toEqual({
      localOnly: false,
      payload: {
        orderId: '7',
        splits: [{ itemIds: ['11'] }, { itemIds: ['12'] }],
      },
    });
  });

  it('uses the synced server order ID before the route order ID', () => {
    expect(
      buildSplitBillRequest({
        routeOrderId: '7',
        serverOrderId: 99,
        seats: 2,
        items: [item('11'), item('12')],
        assignments: { '11': 0, '12': 1 },
      }),
    ).toMatchObject({ payload: { orderId: '99' } });
  });

  it('returns local-only when no valid server order ID exists', () => {
    expect(
      buildSplitBillRequest({
        routeOrderId: 'current',
        serverOrderId: null,
        seats: 2,
        items: [item('local-1'), item('local-2')],
        assignments: { 'local-1': 0, 'local-2': 1 },
      }),
    ).toEqual({ localOnly: true });
  });

  it('rejects server splits when item IDs are not synced order item IDs', () => {
    expect(() =>
      buildSplitBillRequest({
        routeOrderId: '7',
        serverOrderId: null,
        seats: 2,
        items: [item('local-1'), item('12')],
        assignments: { 'local-1': 0, '12': 1 },
      }),
    ).toThrow('Sync this order before splitting by item.');
  });

  it('rejects server splits without at least two non-empty split groups', () => {
    expect(() =>
      buildSplitBillRequest({
        routeOrderId: '7',
        serverOrderId: null,
        seats: 2,
        items: [item('11'), item('12')],
        assignments: { '11': 0, '12': 0 },
      }),
    ).toThrow('Assign items to at least two splits before confirming.');
  });

  it('saves a new local order, maps server item IDs, and splits it into payable tickets', async () => {
    const cartA = { ...item('local-1'), productId: 10, name: 'Espresso' };
    const cartB = { ...item('local-2'), productId: 10, name: 'Espresso' };
    const createOrder = vi.fn(() => Promise.resolve({ orderId: '300', orderNumber: 'ORD-300' }));
    const getOrderDetail = vi.fn(() =>
      Promise.resolve({
        order: {
          id: '300',
          items: [
            { id: '901', menuItemId: '10', name: 'Espresso', quantity: 1 },
            { id: '902', menuItemId: '10', name: 'Espresso', quantity: 1 },
          ],
        },
      }),
    );
    const splitOrder = vi.fn(() => Promise.resolve({ orderIds: ['501', '502'] }));
    const onOrderCreated = vi.fn();

    const result = await confirmSplitBillOrder({
      routeOrderId: 'current',
      serverOrderId: null,
      seats: 2,
      items: [cartA, cartB],
      assignments: { 'local-1': 0, 'local-2': 1 },
      createOrder,
      getOrderDetail,
      splitOrder,
      onOrderCreated,
    });

    expect(createOrder).toHaveBeenCalledTimes(1);
    expect(onOrderCreated).toHaveBeenCalledWith(300);
    expect(getOrderDetail).toHaveBeenCalledWith(300);
    expect(splitOrder).toHaveBeenCalledWith({
      orderId: '300',
      splits: [{ itemIds: ['901'] }, { itemIds: ['902'] }],
    });
    expect(result).toEqual({
      sourceOrderId: 300,
      splitOrderIds: ['501', '502'],
    });
  });

  it('does not create an orphan server order when all items are assigned to one seat', async () => {
    const createOrder = vi.fn();
    await expect(
      confirmSplitBillOrder({
        routeOrderId: 'current',
        serverOrderId: null,
        seats: 2,
        items: [item('local-1'), item('local-2')],
        assignments: { 'local-1': 0, 'local-2': 0 },
        createOrder,
        getOrderDetail: vi.fn(),
        splitOrder: vi.fn(),
      }),
    ).rejects.toThrow('Assign items to at least two splits before confirming.');
    expect(createOrder).not.toHaveBeenCalled();
  });

  it('propagates UnresolvedPriceError when saving a new order fails on unpriced items', async () => {
    const createOrder = vi.fn(() =>
      Promise.reject({
        statusCode: 400,
        json: {
          code: 'unresolved_item_price',
          message: 'Item price could not be resolved',
          failing_menu_item_ids: [10],
        },
      }),
    );

    await expect(
      confirmSplitBillOrder({
        routeOrderId: 'current',
        serverOrderId: null,
        seats: 2,
        items: [item('local-1'), item('local-2')],
        assignments: { 'local-1': 0, 'local-2': 1 },
        createOrder,
        getOrderDetail: vi.fn(),
        splitOrder: vi.fn(),
      }),
    ).rejects.toBeInstanceOf(UnresolvedPriceError);
  });

  it('maps distinct cart lines cleanly to distinct server item IDs', () => {
    const mapped = mapCartLinesToServerItemIds(
      [
        { ...item('a'), productId: 5, name: 'Muffin', quantity: 1 },
        { ...item('b'), productId: 5, name: 'Muffin', quantity: 2 },
      ],
      [
        { id: '101', menuItemId: '5', name: 'Muffin', quantity: 2 },
        { id: '102', menuItemId: '5', name: 'Muffin', quantity: 1 },
      ],
    );
    expect(mapped.get('a')).toBe('102');
    expect(mapped.get('b')).toBe('101');
  });

  it('parses split ticket route state safely', () => {
    expect(
      parseSplitTicketsRouteState({ splitTickets: ['501', '502'], splitIndex: 1 }),
    ).toEqual({ splitTickets: ['501', '502'], splitIndex: 1 });
    expect(parseSplitTicketsRouteState({ splitTickets: ['501'], splitIndex: 0 })).toBeNull();
    expect(parseSplitTicketsRouteState(null)).toBeNull();
  });
});
