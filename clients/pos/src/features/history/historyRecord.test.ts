import { describe, expect, it } from 'vitest';
import { lineSummary, reasonKey, recordRows, valueKey, withPeopleFrom } from './historyRecord';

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
    expect(valueKey('type', 'cash_out')).toBe('history.values.type.cash_out');
    expect(valueKey('review_status', 'pending')).toBe('history.values.review_status.pending');
    expect(valueKey('rate_flag', 'no_server_rate')).toBe('history.values.rate_flag.no_server_rate');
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
    expect(valueKey('flag', 'gap')).toBe('history.values.rate_flag.gap');
    expect(lineSummary(flagged).badges).toEqual(['rate']);
  });

  it('names its coded reason, and leaves other reasons as written', () => {
    expect(reasonKey(flagged, 'no_server_rate')).toBe('history.values.rate_flag.no_server_rate');
    expect(reasonKey({ action: 'register.entry.recorded' }, 'gap')).toBeNull();
    expect(reasonKey(flagged, 'typed by hand')).toBeNull();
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
