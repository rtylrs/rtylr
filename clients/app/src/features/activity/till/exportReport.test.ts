import path from 'node:path';
import { renderHook } from '@testing-library/react';
import { beforeAll, describe, expect, it } from 'vitest';
import type { HistoryLine, HistoryWords } from '@voxire/utils/pos-history';
import { initTestI18nFrom } from '../../../../test/i18nTestInstance';
import { parseCsv } from '../../../shared/lib/csv';
import { buildReportCsv, sheetTime, type ExportReport } from './exportReport';
import { toTillLine } from './tillLine';
import { useTillWords } from './tillWords';

let words: HistoryWords;
beforeAll(async () => {
  await initTestI18nFrom(path.resolve(import.meta.dirname, '../../../locales'), 'en');
  words = renderHook(() => useTillWords()).result.current;
});

const names = {
  locations: new Map([['3', 'Hamra']]),
  registers: new Map([['7', 'Front till']]),
};

function report(lines: Partial<HistoryLine>[], incomplete: string | null = null): ExportReport {
  return {
    title: 'Till history',
    facts: ['2026-12-14 to 2026-12-14, time zone UTC'],
    incomplete,
    eventsNote: 'Do not add the amounts up.',
    timeZone: 'UTC',
    lines: lines.map((over, index) =>
      toTillLine(
        {
          id: String(index + 1),
          action: 'register.entry.recorded',
          entityType: 'register_entry',
          entityId: '555001',
          locationId: '3',
          terminalId: '7',
          employeeId: '42',
          employeeName: 'Rania',
          reason: null,
          note: null,
          before: null,
          after: null,
          correctsId: null,
          createdAt: '2026-12-14T08:00:00Z',
          ...over,
        },
        names,
        words
      )
    ),
  };
}

/** The rows under the column titles, each cell by its title. */
function table(csv: string): Record<string, string>[] {
  const rows = parseCsv(csv);
  const at = rows.findIndex((row) => row[0] === 'Line');
  return rows
    .slice(at + 1)
    .map((row) => Object.fromEntries(rows[at].map((title, index) => [title, row[index]])));
}

describe('the History spreadsheet', () => {
  it('keeps amounts as numbers beside their own currency, with no total', () => {
    const csv = buildReportCsv(
      report([
        { after: { type: 'cash_out', amount: '18.00', currency: 'USD' } },
        { after: { type: 'cash_in', amount: '90000', currency: 'LBP' } },
        {
          action: 'order.discounted',
          before: { discount_amount: 0.1 },
          after: { discount_amount: 0.3, currency: 'USD' },
        },
      ]),
      words
    );
    const rows = table(csv);
    expect(rows.map((row) => [row.Amount, row.Currency])).toEqual([
      ['-18', 'USD'],
      ['90000', 'LBP'],
      ['-0.2', 'USD'],
    ]);
    expect(rows[0]).toMatchObject({ Location: 'Hamra', Register: 'Front till', Person: 'Rania' });
    expect(csv).toContain('Do not add the amounts up.');
  });

  it('leaves a swap without an amount and tells both sides in words', () => {
    const [row] = table(
      buildReportCsv(
        report([
          {
            action: 'register.currency.swapped',
            after: {
              out: { amount: '100.00', currency: 'USD' },
              in: { amount: '8950000', currency: 'LBP' },
            },
          },
        ]),
        words
      )
    );
    expect([row.Amount, row.Currency]).toEqual(['', '']);
    expect(row.About).toBe('100.00 USD for 8950000 LBP');
  });

  it('names a reviewed entry by its type, and a line that asks for a look', () => {
    const cashIn = { type: 'cash_in', without_pin: true };
    const rows = table(
      buildReportCsv(
        report([
          {
            action: 'register.entry.reviewed',
            reason: 'change_for_till',
            before: { ...cashIn, review_status: 'pending' },
            after: { ...cashIn, review_status: 'approved' },
          },
          {
            action: 'register.entry.safe_flagged',
            reason: 'safe_below_zero',
            after: { flags: ['safe_below_zero'], currency: 'USD', amount: '-20.00' },
          },
          { action: 'register.entry.bill_flagged', reason: 'bill_without_supplier', after: {} },
        ]),
        words
      )
    );
    expect(rows.map((row) => [row.Event, row.Reason, row.Marks])).toEqual([
      ['Paid in reviewed by a manager', 'Change for the till', ''],
      ['Safe below zero', 'More was taken back than the safe held', 'Flagged'],
      ['Bill flagged for review', 'The bill names no supplier', ''],
    ]);
    expect(rows[0].Record).toContain('PIN sign-in: None: nobody is named on the entry');
    expect(rows[1].Amount).toBe('-20');
  });

  it('writes text that looks like a formula as text', () => {
    const [row] = table(
      buildReportCsv(
        report([
          {
            employeeName: '=HYPERLINK("http://x")',
            note: '-5+cmd',
            reason: ' @SUM(A1)',
            after: { type: 'cash_out', description: '+1', amount: '5', currency: 'USD' },
          },
        ]),
        words
      )
    );
    expect(row.Person).toBe('\'=HYPERLINK("http://x")');
    expect(row.Note).toBe("'-5+cmd");
    expect(row.Reason).toBe("' @SUM(A1)");
    expect(row.About).toBe("'+1");
    expect(row.Amount).toBe('-5');
  });

  it('says it is incomplete before anything else and after the last line', () => {
    const rows = parseCsv(buildReportCsv(report([{}], 'INCOMPLETE: only the newest 5000'), words));
    expect(rows[0]).toEqual(['INCOMPLETE: only the newest 5000']);
    expect(rows[rows.length - 1]).toEqual(['INCOMPLETE: only the newest 5000']);
    expect(buildReportCsv(report([{}]), words)).not.toContain('INCOMPLETE');
  });

  it('gives the code of each event, also of one it has no words for', () => {
    const rows = table(
      buildReportCsv(report([{ action: 'order.voided' }, { action: 'robot.arm.moved' }]), words)
    );
    expect(rows.map((row) => [row.Event, row['Event code']])).toEqual([
      ['Order voided', 'order.voided'],
      ['Other activity', 'robot.arm.moved'],
    ]);
  });

  it('names a delivery on account, which moves no cash', () => {
    const [row] = table(
      buildReportCsv(
        report([
          {
            after: {
              type: 'delivery_on_account',
              payment_method: 'on_account',
              supplier_name: 'Dairy',
              amount: '40.00',
              currency: 'USD',
            },
          },
        ]),
        words
      )
    );
    expect([row.Event, row.Amount]).toEqual(['Delivery on account', '40']);
    expect(row.Record).toContain('Paid by: On account');
    expect(row.Record).toContain('Supplier: Dairy');
  });

  it('names the line that a line corrects', () => {
    const [review, first] = table(buildReportCsv(report([{ correctsId: '412' }, {}]), words));
    expect([review.Corrects, first.Corrects]).toEqual(['412', '']);
  });

  it('holds nothing the screen does not show', () => {
    const csv = buildReportCsv(
      report([
        {
          after: {
            type: 'cash_out',
            amount: '5',
            currency: 'USD',
            attachment_url: 'https://files.invalid/receipt',
            client_entry_id: 'device-key',
            customer_id: 987654,
          },
        },
      ]),
      words
    );
    expect(csv).not.toMatch(/files\.invalid|device-key|987654|555001/);
  });

  it('marks a person nobody proved it was, and gives the till’s own time', () => {
    const madeAt = '2026-12-13T21:30:00Z';
    const [wrong, late] = table(
      buildReportCsv(
        report([
          { action: 'people.pin_wrong' },
          { action: 'device.synced_late', after: { made_at: madeAt } },
        ]),
        words
      )
    );
    expect(wrong.Person).toBe('Rania (chosen on screen, PIN not accepted)');
    expect(late['Time on the till (UTC)']).toBe(sheetTime(madeAt));
  });

  it('says that a discard is under the till’s account, and gives its details in words', () => {
    const [unproven, proven] = table(
      buildReportCsv(
        report([
          {
            action: 'stock.entry_discarded',
            reason: 'shift_meal',
            after: {
              name: 'Milk',
              quantity: '1.5 l',
              use_kind: 'staff_meal',
              actor_state: 'unproven',
              claimed_by: 'Karim',
              entry_state: 'recorded',
              stock_use_id: 987654,
            },
          },
          { action: 'stock.entry_discarded', reason: 'expired', after: { use_kind: 'waste' } },
        ]),
        words
      )
    );
    expect(unproven.Person).toBe('Till account: Rania');
    expect(unproven.Event).toBe('Stock entry discarded');
    expect(unproven.About).toBe('1.5 l Milk');
    expect(unproven.Reason).toBe('Shift meal');
    expect(unproven.Record).toContain('PIN sign-in of: Karim');
    expect(unproven.Record).toContain('Already recorded: the stock was taken out');
    expect(unproven.Record).not.toMatch(/987654|staff_meal|unproven/);
    expect(proven.Person).toBe('Rania');
    expect(proven.Reason).toBe('Expired');
  });
});
