import { describe, expect, it } from 'vitest';
import {
  codedReasonKey,
  isTillAccount,
  reasonCodes,
  lineSummary,
  personName,
  reasonList,
  splitRejection,
  recordRows,
  reviewedKey,
  valueKey,
  withPeopleFrom,
} from './record';

describe('recordRows', () => {
  it('shows a new record as it became, amounts with their currency', () => {
    const rows = recordRows({
      before: null,
      after: {
        type: 'cash_out',
        amount: '12.500',
        currency: 'KWD',
        description: 'Milk',
        client_entry_id: 'abc',
      },
    });
    expect(rows).toEqual([
      { field: 'type', before: null, after: 'cash_out' },
      { field: 'amount', before: null, after: '12.500 KWD' },
      { field: 'description', before: null, after: 'Milk' },
    ]);
  });

  it('shows an edit as before and after, and a cleared field as removed', () => {
    const rows = recordRows({
      before: { amount: '10.00', currency: 'USD', description: 'Ice' },
      after: { amount: '12.00', currency: 'USD' },
    });
    expect(rows).toEqual([
      { field: 'amount', before: '10.00 USD', after: '12.00 USD' },
      { field: 'description', before: 'Ice', after: null },
    ]);
  });

  it('leaves out what a partial record does not know instead of calling it removed', () => {
    const rows = recordRows({
      before: { order_number: 'A-12', status: 'pending', total: 30, currency: 'USD' },
      after: { partial: true, currency: 'USD', refund_id: 55, amount: 4.5 },
    });
    expect(rows).toEqual([{ field: 'amount', before: null, after: '4.5 USD' }]);
    expect(rows.some((row) => row.after === null)).toBe(false);
  });

  it('leaves out nested values it cannot show as text', () => {
    expect(
      recordRows({
        before: null,
        after: { reason: { code: 'x' }, amount: '' },
      })
    ).toEqual([]);
  });
});

describe('valueKey', () => {
  it('names the codes the server writes', () => {
    expect(valueKey('type', 'cash_out')).toBe('values.type.cash_out');
    expect(valueKey('review_status', 'pending')).toBe('values.review_status.pending');
    expect(valueKey('rate_flag', 'no_server_rate')).toBe('values.rate_flag.no_server_rate');
    for (const status of ['rejected', 'settled', 'written_off', 'voided'])
      expect(valueKey('review_status', status)).toBe(`values.review_status.${status}`);
  });

  it('leaves free text and unknown codes as they are', () => {
    expect(valueKey('description', 'cash_out')).toBeNull();
    expect(valueKey('payment_method', 'voucher')).toBeNull();
  });
});

describe('lineSummary', () => {
  const recorded = 'register.entry.recorded';

  it('reads money out, its description and what needs attention', () => {
    const summary = lineSummary({
      action: recorded,
      before: null,
      after: {
        type: 'drop',
        amount: '200.00',
        currency: 'LBP',
        base_currency: 'USD',
        description: 'Midday drop',
        reason: 'End of rush',
        review_status: 'pending',
        rate_flag: 'gap',
      },
    });
    expect(summary).toMatchObject({
      type: 'drop',
      amount: 200,
      currency: 'LBP',
      direction: 'out',
      description: 'Midday drop',
      reason: 'End of rush',
    });
    expect(summary.badges).toEqual(['rate', 'foreign']);
  });

  it('reads money in with no badges when nothing needs attention', () => {
    const summary = lineSummary({
      action: recorded,
      before: null,
      after: {
        type: 'cash_in',
        amount: 40,
        currency: 'USD',
        base_currency: 'USD',
        review_status: 'none',
      },
    });
    expect(summary.direction).toBe('in');
    expect(summary.amount).toBe(40);
    expect(summary.badges).toEqual([]);
  });

  it('reads an expense as money out under its own name', () => {
    expect(
      lineSummary({ action: 'register.entry.created', before: null, after: { type: 'expense', amount: '12.50' } })
    ).toMatchObject({ direction: 'out', amount: 12.5, type: 'expense' });
    expect(valueKey('type', 'expense')).toBe('values.type.expense');
  });

  it('reads the supplier an expense paid, and none on an expense without one', () => {
    const paid = lineSummary({
      action: recorded,
      before: null,
      after: { type: 'expense', amount: '40.00', supplier_id: '12', supplier_name: ' Abu Ali Dairy ' },
    });
    expect(paid).toMatchObject({ direction: 'out', type: 'expense', supplierName: 'Abu Ali Dairy' });
    expect(
      lineSummary({ action: recorded, before: null, after: { type: 'expense', amount: '4.00' } }).supplierName
    ).toBeNull();
    expect(
      recordRows({ before: null, after: { type: 'expense', supplier_name: 'Abu Ali Dairy' } })
    ).toContainEqual({ field: 'supplier_name', before: null, after: 'Abu Ali Dairy' });
  });

  it('marks a receipt photo and falls back to the record as it was', () => {
    const summary = lineSummary({
      action: 'register.entry.receipt_attached',
      before: { type: 'cash_out', amount: 'not a number', receipt_name: 'Bakery' },
      after: null,
    });
    expect(summary).toMatchObject({ direction: 'out', amount: null, receiptName: 'Bakery' });
    expect(summary.badges).toEqual(['receipt']);
  });
});

describe('a flagged rate line', () => {
  const flagged = {
    action: 'register.entry.rate_flagged',
    before: null,
    after: {
      flag: 'gap',
      currency: 'LBP',
      exchange_rate: '99000',
      server_exchange_rate: '89500',
      gap_percent: '10.61',
    },
  };

  it('shows the state the server writes for it', () => {
    const rows = recordRows(flagged);
    expect(rows.map((row) => [row.field, row.after])).toEqual([
      ['exchange_rate', '99000'],
      ['server_exchange_rate', '89500'],
      ['gap_percent', '10.61%'],
      ['flag', 'gap'],
    ]);
    expect(valueKey('flag', 'gap')).toBe('values.rate_flag.gap');
    expect(lineSummary(flagged).badges).toEqual(['rate']);
  });

  it('names its coded reason, and leaves other reasons as written', () => {
    expect(codedReasonKey(flagged, 'no_server_rate')).toBe('values.rate_flag.no_server_rate');
    expect(codedReasonKey({ action: 'sale.cash.rate_flagged' }, 'gap')).toBe('values.rate_flag.gap');
    expect(codedReasonKey({ action: 'register.entry.recorded' }, 'gap')).toBeNull();
    expect(codedReasonKey(flagged, 'typed by hand')).toBeNull();
  });

  it('names each flag of goods that arrived', () => {
    const goods = { action: 'register.entry.goods_flagged' };
    expect(
      reasonCodes(goods, 'purchase_order_exceeded,a_newer_flag').map((code) =>
        codedReasonKey(goods, code)
      )
    ).toEqual(['goodsFlags.purchase_order_exceeded', null]);
    expect(reasonCodes({ action: 'order.voided' }, 'Spilled, then remade')).toEqual([
      'Spilled, then remade',
    ]);
  });

  it('knows which list an order change or cash entry picked its reason from', () => {
    expect(reasonList({ action: 'order.voided' })).toBe('void');
    expect(reasonList({ action: 'order.refunded' })).toBe('refund');
    expect(reasonList({ action: 'order.discounted' })).toBe('discount');
    expect(reasonList({ action: 'register.entry.receipt_attached' })).toBe('cash');
    expect(reasonList({ action: 'order.item_voided' })).toBeNull();
    expect(reasonList({ action: 'register.currency.swapped' })).toBeNull();
    expect(reasonList({ action: 'register.entry.voided' })).toBe('correction');
  });
});

describe('withPeopleFrom', () => {
  it('adds the named people from lines once, after those already known', () => {
    const known = [{ userId: '1', name: 'Rania' }];
    const people = withPeopleFrom(known, [
      { employeeId: '1', employeeName: 'Rania' },
      { employeeId: '2', employeeName: 'Karim' },
      { employeeId: '2', employeeName: 'Karim' },
      { employeeId: '3', employeeName: null },
    ]);
    expect(people).toEqual([
      { userId: '1', name: 'Rania' },
      { userId: '2', name: 'Karim' },
    ]);
    expect(withPeopleFrom(known, [])).toBe(known);
  });
});

describe('swaps and close counts', () => {
  const swap = {
    action: 'register.currency.swapped',
    before: null,
    after: {
      swap_key: 'k1',
      out: { amount: '100.00', currency: 'USD', entry_id: 1 },
      in: { amount: '8950000.00', currency: 'LBP', exchange_rate: '89500', entry_id: 2 },
    },
  };
  const close = {
    action: 'session.close.counted',
    before: null,
    after: { currency: 'USD', expected: '100.00', counted: '95.00', difference: '-5.00' },
  };

  it('shows an undone entry with its amount and no direction', () => {
    const undone = {
      action: 'register.entry.voided',
      before: null,
      after: { type: 'payout', amount: '12.00', currency: 'USD' },
    };
    expect(lineSummary(undone)).toMatchObject({ amount: 12, currency: 'USD', direction: null });
  });

  it('reads both legs of a swap', () => {
    expect(lineSummary(swap).swap).toEqual({ out: '100.00 USD', in: '8950000.00 LBP' });
    expect(lineSummary(swap).amount).toBeNull();
    expect(recordRows(swap).map((row) => [row.field, row.after])).toEqual([
      ['swap_out', '100.00 USD'],
      ['swap_in', '8950000.00 LBP'],
    ]);
  });

  it('reads a close count, with a short drawer as money out', () => {
    expect(lineSummary(close)).toMatchObject({
      closeCount: { expected: '100.00', counted: '95.00' },
      amount: -5,
      currency: 'USD',
      direction: 'out',
    });
    expect(recordRows(close).map((row) => [row.field, row.after])).toEqual([
      ['expected', '100.00 USD'],
      ['counted', '95.00 USD'],
      ['difference', '-5.00 USD'],
    ]);
    const over = { ...close, after: { ...close.after, difference: '2.00' } };
    expect(lineSummary(over).direction).toBe('in');
    const uncounted = { ...close, after: { currency: 'USD', expected: '100.00' } };
    expect(lineSummary(uncounted)).toMatchObject({
      closeCount: { expected: '100.00', counted: null },
      amount: null,
    });
  });
});

describe('swap legs', () => {
  it('names each leg and says which way its money went', () => {
    const leg = (type: string) => ({
      action: 'register.entry.recorded',
      before: null,
      after: { type, amount: '100.00', currency: 'USD' },
    });
    expect(valueKey('type', 'swap_out')).toBe('values.type.swap_out');
    expect(valueKey('type', 'swap_in')).toBe('values.type.swap_in');
    expect(lineSummary(leg('swap_out')).direction).toBe('out');
    expect(lineSummary(leg('swap_in')).direction).toBe('in');
  });
});

describe('order lines', () => {
  const order = { order_number: 'A-12', status: 'preparing', total: 30, table_id: 11 };

  it('says what was refunded, and marks an override', () => {
    const summary = lineSummary({
      action: 'order.refunded',
      before: order,
      after: { ...order, refund_id: 55, amount: 4.5, approval: 'override' },
    });
    expect(summary).toMatchObject({ amount: 4.5, direction: 'out', badges: ['override'] });
    expect(summary.order?.number).toBe('A-12');
  });

  it('names the item taken off, and whether it had gone to the kitchen', () => {
    const voided = {
      action: 'order.item_voided',
      before: {
        ...order,
        currency: 'LBP',
        item: { item_id: 701, name: 'Latte', quantity: 2, total: 10, after_kitchen: true },
      },
      after: {
        ...order,
        total: 20,
        currency: 'LBP',
        item: { item_id: 701, name: 'Latte', quantity: 2, total: 10, status: 'cancelled' },
      },
    };
    const summary = lineSummary(voided);
    expect(summary.order?.item).toEqual({ name: 'Latte', quantity: 2 });
    expect(summary).toMatchObject({
      amount: 10,
      currency: 'LBP',
      direction: 'out',
      badges: ['kitchen'],
    });
    // The record compares the order with itself, never the item with the order.
    const rows = recordRows(voided);
    expect(rows).toContainEqual({ field: 'total', before: '30', after: '20' });
    expect(rows.find((row) => row.field === 'name')).toBeUndefined();
  });

  it('shows only the new discount, not the order total', () => {
    const summary = lineSummary({
      action: 'order.discounted',
      before: { ...order, discount_amount: 2 },
      after: { ...order, discount_amount: 5, total: 25 },
    });
    expect(summary.amount).toBe(3);
    const none = lineSummary({ action: 'order.discounted', before: order, after: order });
    expect(none).toMatchObject({ amount: null, direction: null });
  });

  it('reads a move by the table names, and a split by its new orders', () => {
    const moved = lineSummary({
      action: 'order.moved',
      before: { ...order, table_name: 'Terrace 1' },
      after: { ...order, table_id: 12, table_name: 'Window 2' },
    });
    expect(moved.order).toMatchObject({
      fromTable: 'Terrace 1',
      toTable: 'Window 2',
      number: 'A-12',
    });
    expect(moved.amount).toBeNull();

    const split = lineSummary({
      action: 'order.split',
      before: order,
      after: { ...order, into_order_ids: [81, 82] },
    });
    expect(split.order).toMatchObject({ splitInto: 2, number: 'A-12' });
  });

  it('names the driver a delivery had and the one it got', () => {
    const changed = lineSummary({
      action: 'order.driver_changed',
      before: { ...order, driver_user_id: 7, driver_name: 'Rami' },
      after: { ...order, driver_user_id: 8, driver_name: 'Sara' },
    });
    expect(changed.order).toMatchObject({ fromDriver: 'Rami', toDriver: 'Sara', number: 'A-12' });
    expect(changed.amount).toBeNull();
    const cleared = lineSummary({
      action: 'order.driver_cleared',
      before: { ...order, driver_name: 'Sara' },
      after: order,
    });
    expect(cleared.order).toMatchObject({ fromDriver: 'Sara', toDriver: null });
  });

  it('shows the total of a voided order as money not kept', () => {
    expect(
      lineSummary({ action: 'order.voided', before: order, after: { ...order, status: 'voided' } })
    ).toMatchObject({ amount: 30, direction: 'out' });
  });

  it('shows what a refund gave back in cash and the drawer that paid it', () => {
    const rows = recordRows({
      before: { ...order, status: 'paid' },
      after: { ...order, status: 'refunded', amount: '100.00', cash_amount: 40, session_id: 12 },
    });
    expect(rows).toContainEqual({ field: 'cash_amount', before: null, after: expect.stringMatching(/^40/) });
    expect(rows).toContainEqual({ field: 'session_id', before: null, after: '12' });
  });

  it('names order codes in the record', () => {
    expect(valueKey('status', 'voided')).toBe('values.status.voided');
    expect(valueKey('approval', 'override')).toBe('values.approval.override');
    expect(valueKey('discount_type', 'percentage')).toBe('values.discount_type.percentage');
  });
});

describe('an order saved again', () => {
  it('lists what was removed and added', () => {
    const summary = lineSummary({
      action: 'order.changed',
      before: { order_number: 'A-12', total: 30 },
      after: {
        order_number: 'A-12',
        total: 15,
        removed_items: [{ name: 'Cake', quantity: 1 }],
        added_items: [{ name: 'Latte', quantity: 1 }, { name: 'bad' }],
      },
    });
    expect(summary.order).toMatchObject({
      number: 'A-12',
      fromTable: null,
      toTable: null,
      removed: [{ name: 'Cake', quantity: 1 }],
      added: [{ name: 'Latte', quantity: 1 }],
    });
  });
});

describe('a reviewed till expense', () => {
  const before = {
    type: 'expense',
    amount: '1000000.00',
    currency: 'LBP',
    category: 'Cleaning',
    review_status: 'pending',
  };
  const after = {
    ...before,
    base_amount: '11.17',
    base_currency: 'USD',
    category: 'Food',
    review_status: 'approved',
    reviewed_by: 'Nadia',
  };

  it('shows what the manager changed beside what was paid', () => {
    const rows = recordRows({ before, after });
    expect(rows).toContainEqual({
      field: 'amount',
      before: '1000000.00 LBP',
      after: '1000000.00 LBP',
    });
    expect(rows).toContainEqual({
      field: 'base_amount',
      before: null,
      after: '11.17 USD',
    });
    expect(rows).toContainEqual({
      field: 'category',
      before: 'Cleaning',
      after: 'Food',
    });
    expect(valueKey('review_status', 'approved')).toBe('values.review_status.approved');
  });

  it('names a manager who is not on the location staff', () => {
    expect(personName({ employeeName: null, after })).toBe('Nadia');
    expect(personName({ employeeName: 'Rania', after })).toBe('Rania');
    expect(personName({ employeeName: null, after: before })).toBeNull();
  });

  it('offers that manager in the person filter', () => {
    expect(withPeopleFrom([], [{ employeeId: '99', employeeName: null, after }])).toEqual([
      { userId: '99', name: 'Nadia' },
    ]);
  });
});

describe('stock used without a sale', () => {
  const after = {
    name: 'Milk',
    quantity: '3 l',
    staff_name: 'Rana',
    staff_state: 'left',
    stock_state: 'below_zero',
    cost: '13.000',
    cost_currency: 'KWD',
    cost_state: 'partial',
  };

  it('shows what left the stock, for whom and what it cost', () => {
    expect(recordRows({ before: null, after })).toEqual([
      { field: 'name', before: null, after: 'Milk' },
      { field: 'quantity', before: null, after: '3 l' },
      { field: 'staff_name', before: null, after: 'Rana' },
      { field: 'staff_state', before: null, after: 'left' },
      { field: 'stock_state', before: null, after: 'below_zero' },
      { field: 'cost', before: null, after: '13.000 KWD' },
      { field: 'cost_state', before: null, after: 'partial' },
    ]);
    expect(valueKey('cost_state', 'none')).toBe('values.cost_state.none');
  });

  it('does not say a full cost is full', () => {
    const rows = recordRows({ before: null, after: { ...after, cost_state: 'full' } });
    expect(rows.map((row) => row.field)).not.toContain('cost_state');
  });

  it('names the item on the list line and the list its reason is from', () => {
    const line = { action: 'stock.wasted', before: null, after };
    expect(lineSummary(line).description).toBe('3 l Milk');
    expect(lineSummary(line).amount).toBeNull();
    expect(reasonList({ action: 'stock.wasted' })).toBe('waste');
    expect(reasonList({ action: 'stock.staff_meal' })).toBe('staff_meal');
    expect(reasonList({ action: 'stock.used_in_service' })).toBeNull();
  });

  it('says who discarded a refused entry, whose it was and why', () => {
    const discarded = {
      name: 'Milk',
      quantity: '1.5 l',
      use_kind: 'staff_meal',
      actor_state: 'unproven',
      claimed_by: 'Rana',
      made_by: 'Karim',
      made_by_state: 'told',
      discarded_at: '2026-12-26T09:00:00Z',
      refusal: 'The Register is not turned on for this business',
      entry_state: 'recorded',
      stock_use_id: 71,
    };
    const line = { action: 'stock.entry_discarded', before: null, after: discarded };
    expect(lineSummary(line).description).toBe('1.5 l Milk');
    const rows = recordRows(line).map((row) => row.field);
    expect(rows).toEqual([
      'name', 'quantity', 'actor_state', 'claimed_by', 'use_kind', 'made_by', 'made_by_state',
      'discarded_at', 'refusal', 'entry_state',
    ]);
    expect(valueKey('entry_state', 'recorded')).toBe('values.entry_state.recorded');
    expect(reasonList(line)).toBe('staff_meal');
    expect(reasonList({ ...line, after: { use_kind: 'waste' } })).toBe('waste');
    expect(reasonList({ ...line, after: { use_kind: 'used_in_service' } })).toBeNull();
    expect(reasonList({ action: line.action, after: null })).toBeNull();
    expect(isTillAccount(line)).toBe(true);
    expect(isTillAccount({ after: {} })).toBe(false);
  });
});

describe('a reviewed entry', () => {
  const action = 'register.entry.reviewed';

  it('has its own words for each type, and shared ones for a type without any', () => {
    const key = (state: Record<string, unknown>) =>
      reviewedKey(lineSummary({ action, before: null, after: state }));
    expect(['expense', 'cash_in', 'drop', 'swap_out'].map((type) => key({ type }))).toEqual([
      'reviewed.expense',
      'reviewed.cash_in',
      'reviewed.drop',
      'reviewed.swap',
    ]);
    expect(
      key({ out: { amount: '100', currency: 'USD' }, in: { amount: '90', currency: 'EUR' } })
    ).toBe('reviewed.swap');
    expect(key({ type: 'not_known_yet' })).toBeNull();
    expect(key({})).toBeNull();
  });

  it('picks the reason of a confirmed entry from the cash list', () => {
    expect(reasonList({ action })).toBe('cash');
    expect(reasonList({ action, after: { review_status: 'approved' } })).toBe('cash');
  });

  it('picks the reason of a rejected entry from the correction list', () => {
    expect(reasonList({ action, after: { review_status: 'rejected' } })).toBe('correction');
  });

  it.each([
    ['wrong_amount', 'wrong_amount', null],
    ['wrong_amount: Typed 25: not 12', 'wrong_amount', 'Typed 25: not 12'],
    ['Wrong till: Typed 25', 'Wrong till: Typed 25', null],
    ['أُدخل بالخطأ', 'أُدخل بالخطأ', null],
  ])('takes the note off a listed reason, and leaves other text whole: %s', (text, reason, note) => {
    expect(splitRejection(text)).toEqual({ reason, note });
  });

  it('says when the entry was made without a PIN, and nothing when it was not', () => {
    const rows = (without_pin?: boolean) =>
      recordRows({ before: { without_pin }, after: { without_pin } });
    expect(rows(true)).toEqual([{ field: 'without_pin', before: 'true', after: 'true' }]);
    expect(rows(false)).toEqual([]);
    expect(rows()).toEqual([]);
    expect(valueKey('without_pin', 'true')).toBe('values.without_pin.true');
  });
});

describe('a line that asks for a look', () => {
  it('marks a safe below zero, and names its reason', () => {
    const line = {
      action: 'register.entry.safe_flagged',
      before: null,
      after: { flags: ['safe_below_zero'], currency: 'USD', amount: '-20.00' },
    };
    expect(lineSummary(line)).toMatchObject({
      amount: -20,
      currency: 'USD',
      direction: null,
      badges: ['flagged'],
    });
    expect(codedReasonKey(line, 'safe_below_zero')).toBe('safeFlags.safe_below_zero');
    expect(codedReasonKey(line, 'Something else')).toBeNull();
  });

  it('names the reason of a flagged bill', () => {
    const line = { action: 'register.entry.bill_flagged' };
    expect(codedReasonKey(line, 'bill_without_supplier')).toBe('billFlags.bill_without_supplier');
    expect(codedReasonKey(line, 'Something else')).toBeNull();
  });
});
