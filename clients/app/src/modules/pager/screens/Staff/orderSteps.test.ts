import { describe, expect, it } from 'vitest';
import {
  capacityChoices,
  menuOrderTypesPatch,
  orderStage,
  pendingFirst,
  shiftedEta,
} from './orderSteps';

describe('order steps on the board', () => {
  it('reads the stage of an order ticket and none for a walk-in phone', () => {
    expect(orderStage({ id: '1', orderId: '7', orderStatus: 'pending', status: 'waiting' })).toBe(
      'pending'
    );
    expect(orderStage({ id: '2', status: 'waiting', label: '41' })).toBeNull();
    // An unknown step still lands in a lane the staff can act on.
    expect(orderStage({ id: '3', orderId: '8', status: 'ready' })).toBe('ready');
    expect(orderStage({ id: '4', orderId: '9', status: 'waiting' })).toBe('confirmed');
  });

  it('puts orders waiting to be accepted first and keeps the rest in order', () => {
    const tickets = [
      { id: 'a', label: '1' },
      { id: 'b', orderId: '2', orderStatus: 'preparing' },
      { id: 'c', orderId: '3', orderStatus: 'pending' },
      { id: 'd', label: '4' },
      { id: 'e', orderId: '5', orderStatus: 'pending' },
    ];
    expect(pendingFirst(tickets).map((ticket) => ticket.id)).toEqual(['c', 'e', 'a', 'b', 'd']);
  });

  it.each([
    [10, -5, 5],
    [3, -5, 1],
    [1, -5, null],
    [10, 15, 25],
    [118, 5, 120],
    [120, 5, null],
    [null, 5, 5],
    [null, -5, null],
    [0, 15, 15],
  ])('moves an estimate of %s min by %s to %s', (left, step, expected) => {
    expect(shiftedEta(left, step)).toBe(expected);
  });

  it('sends the menu order types as one list, empty for none', () => {
    expect(menuOrderTypesPatch(['pickup', 'self_service'], 'dine_in', true)).toBe(
      'self_service,pickup,dine_in'
    );
    expect(menuOrderTypesPatch(['pickup'], 'pickup', false)).toBe('');
    expect(menuOrderTypesPatch(undefined, 'pickup', true)).toBe('pickup');
  });

  it('keeps a saved kitchen capacity that is not one of the choices', () => {
    const choices = capacityChoices(7);
    expect(choices).toContain(7);
    expect(choices[0]).toBe(0);
    expect([...choices].sort((a, b) => a - b)).toEqual(choices);
  });
});
