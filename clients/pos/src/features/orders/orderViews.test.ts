import { describe, expect, it } from 'vitest';
import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { orderViewOf, orderViewStatusQuery, sortActiveOrders } from './orderViews';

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
