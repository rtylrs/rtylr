import { describe, expect, it } from 'vitest';
import { recordRows } from './historyRecord';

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
