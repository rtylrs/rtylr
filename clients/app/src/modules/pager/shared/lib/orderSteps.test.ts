import { describe, expect, it } from 'vitest';
import { alertKind, etaRange, orderStep } from './orderSteps';

const NOW = '2026-12-02T10:00:00.000Z';
const inMinutes = (minutes: number): string =>
  new Date(Date.parse(NOW) + minutes * 60_000).toISOString();

describe('the estimate as a short range', () => {
  it.each([
    [17, { from: 15, to: 20 }],
    [15, { from: 15, to: 20 }],
    [3, { from: 1, to: 5 }],
    [0.5, { from: 1, to: 5 }],
  ])('reads %s minutes left as %o', (minutes, range) => {
    expect(etaRange(inMinutes(minutes), NOW)).toEqual(range);
  });

  it('says "soon" once the estimate has passed, by the server clock', () => {
    expect(etaRange(inMinutes(-2), NOW)).toBe('soon');
  });

  it('has nothing to show without an estimate', () => {
    expect(etaRange(undefined, NOW)).toBeNull();
    expect(etaRange(inMinutes(10), undefined)).toBeNull();
  });
});

describe('order steps', () => {
  it('maps the order to the step the customer sees, and a walk-in to none', () => {
    expect(orderStep({ status: 'waiting', orderStatus: 'pending' })).toBe('received');
    expect(orderStep({ status: 'waiting', orderStatus: 'confirmed' })).toBe('accepted');
    expect(orderStep({ status: 'ready', orderStatus: 'ready' })).toBe('ready');
    expect(orderStep({ status: 'collected', orderStatus: 'collected' })).toBe('collected');
    expect(orderStep({ status: 'waiting' })).toBeNull();
  });

  it('names the alert that is ringing, and nothing once it was answered', () => {
    const accepted = { status: 'waiting', orderStatus: 'confirmed', alertAt: NOW };
    expect(alertKind(accepted)).toBe('confirmed');
    expect(alertKind({ ...accepted, orderStatus: 'preparing' })).toBe('preparing');
    expect(alertKind({ status: 'cancelled', orderStatus: 'cancelled', alertAt: NOW })).toBe(
      'cancelled'
    );
    expect(alertKind({ status: 'ready', readyAt: NOW, remindedAt: NOW })).toBe('remind');
    expect(alertKind({ ...accepted, acknowledgedAt: NOW })).toBeNull();
    expect(alertKind({ status: 'waiting', orderStatus: 'confirmed' })).toBeNull();
  });
});
