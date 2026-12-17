import { describe, expect, it } from 'vitest';
import { parseOrderNotes } from './orderNotes';

describe('parseOrderNotes', () => {
  it.each([
    ['nothing', undefined, '', ''],
    ['a menu order with no note', 'Display currency: USD', '', ''],
    ['a menu note', 'No onions\nDisplay currency: USD', 'No onions', ''],
    [
      'a delivery order',
      'Ring the bell\nDelivery address: 12 Hamra St\nFloor 3\nDisplay currency: LBP',
      'Ring the bell',
      '12 Hamra St\nFloor 3',
    ],
    ['an address with no note', 'Delivery address: 12 Hamra St\nDisplay currency: USD', '', '12 Hamra St'],
    ['a note of several lines', 'No onions\nExtra napkins\nDisplay currency: USD', 'No onions\nExtra napkins', ''],
    ['an Arabic note', 'بدون بصل\nDisplay currency: USD', 'بدون بصل', ''],
    ['a voided menu order', 'No onions\nDisplay currency: USD [Voided: customer left]', 'No onions', ''],
    ['a discounted, then held register order', 'Table by the door [Discount: staff] [Held: waiting]', 'Table by the door', ''],
    ['a void reason with brackets', 'Window seat [Voided: guest [VIP] left]', 'Window seat', ''],
    ['two reasons with brackets', 'Window seat [Discount: [staff]] [Held: [bar] 2]', 'Window seat', ''],
    ['a voided menu order with brackets', 'No onions\nDisplay currency: USD [Voided: [VIP] left]', 'No onions', ''],
    ['a customer who typed a tag', 'Seat [Held: by me]\nDisplay currency: USD', 'Seat [Held: by me]', ''],
    ['a register order with only a tag', ' [Voided: mistake]', '', ''],
    ['brackets the customer typed', 'Sauce [on the side]\nDisplay currency: USD', 'Sauce [on the side]', ''],
    ['a cashier note about an address', 'Delivery address: ask Sara', 'Delivery address: ask Sara', ''],
  ])('reads %s', (_case, notes, note, deliveryAddress) => {
    expect(parseOrderNotes(notes)).toEqual({ note, deliveryAddress });
  });
});
