import { describe, expect, it } from 'vitest';
import { toHistoryPage } from './line';

describe('toHistoryPage', () => {
  it('reads states, drops incomplete lines and treats an unknown scope as own', () => {
    const page = toHistoryPage({
      scope: 'everything',
      nextCursor: '',
      logs: [
        {
          id: '1',
          action: 'register.entry.recorded',
          createdAt: '2026-12-14T08:00:00Z',
          afterState: '{"amount":"5.00"}',
          beforeState: 'not json',
        },
        { id: '2', createdAt: '2026-12-14T08:00:00Z' },
        {
          id: '3',
          action: 'people.pin.signed_in',
          createdAt: '2026-12-14T09:00:00Z',
          afterState: '[1,2]',
          employeeName: '  ',
        },
      ],
    });
    expect(page.scope).toBe('own');
    expect(page.nextCursor).toBeNull();
    expect(page.lines.map((line) => line.id)).toEqual(['1', '3']);
    expect(page.lines[0].after).toEqual({ amount: '5.00' });
    expect(page.lines[0].before).toBeNull();
    expect(page.lines[1].after).toBeNull();
    expect(page.lines[1].employeeName).toBeNull();
  });
});
