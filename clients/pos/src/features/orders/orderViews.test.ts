import { describe, expect, it } from 'vitest';
import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { isOnlineMenuOrder, orderViewOf, orderViewStatusQuery, sortActiveOrders } from './orderViews';

describe('orderViewOf', () => {
  it('puts every order still in progress under Active', () => {
    for (const status of ['pending', 'confirmed', 'preparing', 'ready']) {
      expect(orderViewOf(status)).toBe('active');
    }
  });

  it('puts finished orders under Past', () => {
    for (const status of ['served', 'paid', 'cancelled', 'voided', 'refunded']) {
      expect(orderViewOf(status)).toBe('past');
    }
  });

  it('leaves held orders to the Held screen, as the sidebar count does', () => {
    expect(orderViewOf('held')).toBeNull();
    expect(orderViewOf(undefined)).toBeNull();
  });
});

describe('orderViewStatusQuery', () => {
  it('asks for every status of the view, or just the selected chip', () => {
    expect(orderViewStatusQuery('active', 'all')).toBe('pending,confirmed,preparing,ready');
    expect(orderViewStatusQuery('past', 'all')).toBe('served,paid,cancelled,voided,refunded');
    expect(orderViewStatusQuery('past', 'paid')).toBe('paid');
  });
});

describe('isOnlineMenuOrder', () => {
  const none = [undefined, '', '0'];

  it.each(none.flatMap((sessionId) => [...none, '7'].map((staffId) => ({ sessionId, staffId }))))(
    'counts an order without a register session as online: %j',
    (order) => expect(isOnlineMenuOrder(order)).toBe(true)
  );

  it.each(none)('still counts it once its cash is in a drawer, with staff %j', (staffId) => {
    expect(isOnlineMenuOrder({ sessionId: '4', staffId })).toBe(true);
  });

  it('reads ids that arrive as numbers', () => {
    const numbers: Order = JSON.parse('{"sessionId":4,"staffId":7}');
    expect(isOnlineMenuOrder(numbers)).toBe(false);
    expect(isOnlineMenuOrder({ ...numbers, ...JSON.parse('{"staffId":0}') })).toBe(true);
  });

  it('does not count an order a staff member made at a register', () => {
    expect(isOnlineMenuOrder({ sessionId: '4', staffId: '7' })).toBe(false);
  });
});

describe('sortActiveOrders', () => {
  const order = (id: string, status: string, createdAt: string): Order => ({
    id,
    status,
    createdAt,
  });

  it('puts pending orders on top, then the oldest first', () => {
    const sorted = sortActiveOrders([
      order('new-ready', 'ready', '2026-12-02T10:30:00Z'),
      order('new-pending', 'pending', '2026-12-02T10:20:00Z'),
      order('old-preparing', 'preparing', '2026-12-02T09:00:00Z'),
      order('old-pending', 'pending', '2026-12-01T18:00:00Z'),
    ]);
    expect(sorted.map((o) => o.id)).toEqual([
      'old-pending',
      'new-pending',
      'old-preparing',
      'new-ready',
    ]);
  });
});
