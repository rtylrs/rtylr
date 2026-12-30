import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import type { HistoryLine, HistoryPage } from '@voxire/utils/pos-history';

const { flag, fetchHistoryPage, fetchLocationStaff, fetchLocationTerminalNames } = vi.hoisted(
  () => ({
    flag: { on: true },
    fetchHistoryPage: vi.fn(),
    fetchLocationStaff: vi.fn(),
    fetchLocationTerminalNames: vi.fn(),
  })
);

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => flag.on,
}));

vi.mock('./historyApi', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./historyApi')>()),
  fetchHistoryPage,
  fetchLocationStaff,
  fetchLocationTerminalNames,
}));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({
    title,
    subtitle,
    children,
  }: {
    title: string;
    subtitle?: string;
    children: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      {subtitle && <p>{subtitle}</p>}
      {children}
    </div>
  ),
}));

import HistoryScreen from './index';
import { switchLanguage } from '../../test/i18n';

function line(overrides: Partial<HistoryLine>): HistoryLine {
  return {
    id: '1',
    action: 'register.entry.recorded',
    entityType: 'register_entry',
    entityId: '55',
    locationId: '3',
    terminalId: '7',
    employeeId: '42',
    employeeName: 'Rania',
    reason: null,
    note: null,
    before: null,
    after: { type: 'cash_out', amount: '12.00', currency: 'USD' },
    correctsId: null,
    createdAt: '2026-12-14T08:30:00Z',
    ...overrides,
  };
}

function page(
  lines: HistoryLine[],
  scope: HistoryPage['scope'] = 'own',
  nextCursor: string | null = null
): HistoryPage {
  return { lines, scope, nextCursor };
}

function renderScreen() {
  return render(
    <MemoryRouter initialEntries={['/history']}>
      <Routes>
        <Route path="/history" element={<HistoryScreen />} />
        <Route path="/" element={<p>Terminal screen</p>} />
      </Routes>
    </MemoryRouter>
  );
}

describe('HistoryScreen', () => {
  beforeEach(() => {
    flag.on = true;
    fetchHistoryPage.mockReset();
    fetchLocationStaff.mockReset();
    fetchLocationStaff.mockResolvedValue([{ userId: '42', name: 'Rania' }]);
    fetchLocationTerminalNames.mockReset();
    fetchLocationTerminalNames.mockResolvedValue(new Map([['7', 'Front till']]));
    useTerminalContextStore.setState({ locationId: 3, terminalId: 7 });
    useEmployeeSessionStore.setState({ employee: null });
  });

  afterEach(async () => {
    cleanup();
    await switchLanguage('en');
  });

  it('sends the cashier back to the terminal while the Register flag is off', () => {
    flag.on = false;
    renderScreen();
    expect(screen.getByText('Terminal screen')).toBeTruthy();
    expect(fetchHistoryPage).not.toHaveBeenCalled();
  });

  it('says what happened on the line itself, without opening it', async () => {
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          after: {
            reason: 'Supplier',
            type: 'cash_out',
            amount: '18.00',
            currency: 'LBP',
            base_currency: 'USD',
            description: 'Morning bread',
            review_status: 'pending',
            attachment_url: 'https://cdn.example.test/r.jpg',
          },
        }),
        line({
          id: '2',
          employeeName: 'Karim',
          after: { type: 'cash_in', amount: '40.00', currency: 'USD' },
        }),
      ])
    );
    renderScreen();

    const out = await screen.findByRole('button', { name: /Paid out · Morning bread/ });
    expect(within(out).getByText(/^\u2212.*18/)).toBeTruthy();
    expect(within(out).getByText('Rania')).toBeTruthy();
    expect(within(out).getByText('Front till')).toBeTruthy();
    expect(within(out).getByText('Reason: Supplier')).toBeTruthy();
    expect(within(out).getByText('Receipt photo')).toBeTruthy();
    expect(within(out).getByText('In LBP')).toBeTruthy();

    const into = screen.getByRole('button', { name: /Paid in/ });
    expect(within(into).getByText(/^\+.*40/)).toBeTruthy();
    expect(within(into).queryByText('In LBP')).toBeNull();
    expect(within(into).getByText('Karim')).toBeTruthy();
    expect(within(into).queryByText(/Reason/)).toBeNull();
  });

  it.each([
    ['en' as const, /Customer payment/, /Customer deposit/],
    ['fr' as const, /Paiement d’un client/, /Acompte d’un client/],
    ['ar' as const, /دفعة من عميل/, /عربون من عميل/],
  ])('names money from a customer and shows it coming in, in %s', async (language, payment, deposit) => {
    await switchLanguage(language);
    fetchHistoryPage.mockResolvedValue(
      page([
        line({ after: { type: 'customer_payment', amount: '25.00', currency: 'USD' } }),
        line({ id: '2', after: { type: 'customer_deposit', amount: '60.00', currency: 'USD' } }),
      ])
    );
    renderScreen();

    const paid = await screen.findByRole('button', { name: payment });
    expect(within(paid).getByText(/^\+.*25/)).toBeTruthy();
    const held = screen.getByRole('button', { name: deposit });
    expect(within(held).getByText(/^\+.*60/)).toBeTruthy();
    expect(screen.queryByText(/customer_(payment|deposit)/)).toBeNull();
  });

  it.each([
    ['en' as const, /^Paid supplier Abu Ali Dairy · Milk crates/, /^Expense · Taxi/, 'Supplier'],
    ['fr' as const, /^Fournisseur payé\s: Abu Ali Dairy · Milk crates/, /^Dépense · Taxi/, 'Fournisseur'],
    ['ar' as const, /^دفع للمورّد \u2068Abu Ali Dairy\u2069 · Milk crates/, /^مصروف · Taxi/, 'المورّد'],
  ])('names the supplier a payment went to, in %s', async (language, paid, plain, field) => {
    await switchLanguage(language);
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          after: {
            type: 'expense',
            amount: '40.00',
            currency: 'USD',
            supplier_id: '12',
            supplier_name: 'Abu Ali Dairy',
            description: 'Milk crates',
          },
        }),
        line({ id: '2', after: { type: 'expense', amount: '4.00', currency: 'USD', description: 'Taxi' } }),
      ])
    );
    renderScreen();

    const payment = await screen.findByRole('button', { name: paid });
    expect(within(payment).getByText(/^\u2212.*40/)).toBeTruthy();
    expect(screen.getByRole('button', { name: plain })).toBeTruthy();

    fireEvent.click(payment);
    expect(await screen.findByText(field)).toBeTruthy();
  });

  it('opens today at this register and shows a line’s record, reason and note', async () => {
    fetchHistoryPage.mockResolvedValue(page([line({ reason: 'Wrong amount', note: 'Typed 120' })]));
    renderScreen();

    fireEvent.click(await screen.findByRole('button', { name: /Paid out/ }));
    expect(fetchHistoryPage.mock.calls[0][0]).toMatchObject({
      locationId: 3,
      terminalId: 7,
      group: null,
    });

    const detail = screen.getByRole('region', {
      name: 'Register entry recorded',
    });
    expect(within(detail).getByText('Wrong amount')).toBeTruthy();
    expect(within(detail).getByText('Typed 120')).toBeTruthy();
    expect(within(detail).getByText('12.00 USD')).toBeTruthy();
    expect(within(detail).getByText('Front till')).toBeTruthy();
    expect(within(detail).getByText('Paid out')).toBeTruthy();
    expect(within(detail).queryByText('cash_out')).toBeNull();
    expect(
      screen.getByText('Your own actions at this location from the last 24 hours')
    ).toBeTruthy();
    expect(screen.queryByLabelText('Person')).toBeNull();
  });

  it('lets a manager pick a person and every register, and pages on', async () => {
    fetchHistoryPage.mockResolvedValueOnce(page([line({})], 'location', 'cursor-2'));
    fetchHistoryPage.mockResolvedValue(
      page([line({ id: '2', employeeName: 'Karim' })], 'location')
    );
    renderScreen();

    await screen.findByText('Everyone at this location');
    await waitFor(() => expect(screen.getByRole('option', { name: 'Rania' })).toBeTruthy());

    fireEvent.click(screen.getByRole('button', { name: 'Show more' }));
    expect(await screen.findByText('Karim')).toBeTruthy();
    expect(fetchHistoryPage.mock.calls[1][0]).toMatchObject({
      cursor: 'cursor-2',
    });

    fireEvent.click(screen.getByRole('radio', { name: 'All registers' }));
    fireEvent.change(screen.getByLabelText('Person'), {
      target: { value: '42' },
    });
    await waitFor(() =>
      expect(fetchHistoryPage.mock.lastCall?.[0]).toMatchObject({
        terminalId: null,
        employeeId: '42',
        cursor: null,
      })
    );
  });

  it('names a cash entry’s built-in reason once, with its note', async () => {
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          reason: 'small_purchase',
          note: 'Lemons',
          after: { type: 'cash_out', amount: '12.00', currency: 'USD', reason: 'small_purchase' },
        }),
      ])
    );
    renderScreen();
    fireEvent.click(await screen.findByRole('button', { name: /Small purchase/ }));
    const detail = screen.getByRole('region', { name: 'Register entry recorded' });
    expect(within(detail).getAllByText('Small purchase')).toHaveLength(1);
    expect(within(detail).getByText('Lemons')).toBeTruthy();
    expect(screen.queryByText(/small_purchase/)).toBeNull();
  });

  it('keeps what a cashier typed on a drop on its line, which has no reason', async () => {
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          note: 'Evening drop',
          after: { type: 'drop', amount: '80.00', currency: 'USD' },
        }),
      ])
    );
    renderScreen();
    const row = await screen.findByRole('button', { name: /Evening drop/ });
    expect(row.textContent).not.toContain('Reason');
  });

  it('says what Other was on its line', async () => {
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          reason: 'other',
          note: 'Found in a jacket',
          after: { type: 'cash_in', amount: '20.00', currency: 'USD', reason: 'other' },
        }),
        line({ id: '2', reason: 'other', after: { type: 'cash_in', amount: '5.00', currency: 'USD' } }),
      ])
    );
    renderScreen();
    expect(await screen.findByRole('button', { name: /Reason: Other.*Found in a jacket/ })).toBeTruthy();
    expect(screen.getAllByRole('button', { name: /Reason: Other/ })).toHaveLength(2);
  });

  it('shows an older entry’s typed reason as it was written', async () => {
    fetchHistoryPage.mockResolvedValue(
      page([
        line({ after: { type: 'cash_out', amount: '12.00', currency: 'USD', reason: 'Milk' } }),
      ])
    );
    renderScreen();
    expect(await screen.findByRole('button', { name: /Reason: Milk/ })).toBeTruthy();
  });

  it('names a built-in void reason in Arabic and keeps the note as written', async () => {
    await switchLanguage('ar');
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          action: 'order.voided',
          entityType: 'order',
          reason: 'customer_left',
          note: 'Table 6',
          before: { order_number: 'A-12', status: 'preparing', total: 30 },
          after: { order_number: 'A-12', status: 'voided', total: 30 },
        }),
      ])
    );
    renderScreen();

    const row = await screen.findByRole('button', { name: /غادر العميل/ });
    expect(row.textContent).not.toContain('customer_left');
    fireEvent.click(row);
    expect(screen.getAllByText('غادر العميل').length).toBeGreaterThan(0);
    expect(screen.getByText('Table 6')).toBeTruthy();
  });

  it.each([
    ['ar', 'wrong_amount: Typed 25', 'مبلغ خاطئ: Typed 25'],
    ['fr', 'أُدخل بالخطأ', 'أُدخل بالخطأ'],
  ] as const)('names the reason of a rejected entry in %s: %s', async (language, reason, shown) => {
    await switchLanguage(language);
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          action: 'register.entry.reviewed',
          reason,
          before: { type: 'expense', review_status: 'pending' },
          after: { type: 'expense', review_status: 'rejected' },
        }),
      ])
    );
    renderScreen();

    fireEvent.click(await screen.findByRole('button', { name: new RegExp(shown) }));
    expect(screen.getByText(shown)).toBeTruthy();
  });

  it('says who took a delivery order, in English and Arabic', async () => {
    const order = { order_number: 'A-12', status: 'ready', total: 30 };
    const change = (id: string, action: string, from?: string, to?: string) =>
      line({
        id,
        action,
        entityType: 'order',
        before: { ...order, ...(from ? { driver_name: from } : {}) },
        after: { ...order, ...(to ? { driver_name: to } : {}) },
      });
    fetchHistoryPage.mockResolvedValue(
      page([
        change('1', 'order.driver_assigned', undefined, 'Rami'),
        change('2', 'order.driver_changed', 'Rami', 'Sara'),
        change('3', 'order.driver_cleared', 'Sara'),
      ])
    );
    renderScreen();
    expect(await screen.findByText('Driver set · Rami · Order A-12')).toBeTruthy();
    expect(screen.getByText('Driver changed · Rami to Sara · Order A-12')).toBeTruthy();
    fireEvent.click(screen.getByText('Driver removed · Sara · Order A-12'));
    expect(screen.getByText('Driver')).toBeTruthy();
    cleanup();
    await switchLanguage('ar');
    renderScreen();
    expect(await screen.findByText(/^إزالة السائق/)).toBeTruthy();
  });

  it('says what happened to an order on its line, without opening it', async () => {
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          action: 'order.item_voided',
          entityType: 'order',
          reason: 'Customer changed their mind',
          before: {
            order_number: 'A-12',
            status: 'preparing',
            total: 30,
            item: { item_id: 701, name: 'Latte', quantity: 2, total: 10, after_kitchen: true },
          },
          after: {
            order_number: 'A-12',
            status: 'preparing',
            total: 20,
            item: { item_id: 701, name: 'Latte', quantity: 2, total: 10, status: 'cancelled' },
          },
        }),
        line({
          id: '2',
          action: 'order.moved',
          entityType: 'order',
          before: { order_number: 'A-12', total: 20, table_name: 'Terrace 1' },
          after: { order_number: 'A-12', total: 20, table_name: 'Window 2' },
        }),
        line({
          id: '4',
          action: 'order.changed',
          entityType: 'order',
          before: { order_number: 'C-7', total: 30 },
          after: {
            order_number: 'C-7',
            total: 20,
            removed_items: [{ name: 'Cake', quantity: 1 }],
            added_items: [{ name: 'Latte', quantity: 2 }],
          },
        }),
        line({
          id: '3',
          action: 'order.refunded',
          entityType: 'order',
          before: { order_number: 'B-3', total: 30 },
          after: { order_number: 'B-3', total: 30, amount: 4.5, approval: 'override' },
        }),
      ])
    );
    renderScreen();

    const removed = await screen.findByRole('button', {
      name: /Item removed · 2 × Latte · Order A-12/,
    });
    expect(within(removed).getByText('After kitchen')).toBeTruthy();
    expect(within(removed).getByText('Reason: Customer changed their mind')).toBeTruthy();
    expect(
      screen.getByRole('button', { name: /Order moved · Terrace 1 to Window 2 · Order A-12/ })
    ).toBeTruthy();
    expect(
      screen.getByRole('button', {
        name: /Order changed · Removed 1 × Cake · Added 2 × Latte · Order C-7/,
      })
    ).toBeTruthy();
    const refund = screen.getByRole('button', { name: /Refund · Order B-3/ });
    expect(within(refund).getByText('Override')).toBeTruthy();
    expect(within(refund).getByText(/^\u2212.*4\.50/)).toBeTruthy();

    fireEvent.click(refund);
    const detail = screen.getByRole('region', { name: 'Refund' });
    expect(within(detail).getByText('Manager override')).toBeTruthy();
  });

  it('names a flagged rate on its line and in its record', async () => {
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          action: 'register.entry.rate_flagged',
          reason: 'gap',
          after: {
            flag: 'gap',
            currency: 'LBP',
            server_exchange_rate: '89500',
            gap_percent: '10.61',
          },
        }),
      ])
    );
    renderScreen();

    const row = await screen.findByRole('button', { name: /Exchange rate flagged for review/ });
    expect(within(row).getByText('Reason: Far from the server rate')).toBeTruthy();
    expect(within(row).getByText('Rate flagged')).toBeTruthy();
    fireEvent.click(row);
    const detail = screen.getByRole('region', { name: 'Exchange rate flagged for review' });
    expect(within(detail).getByText('10.61%')).toBeTruthy();
    expect(within(detail).getByText('89500')).toBeTruthy();
    expect(within(detail).queryByText('gap')).toBeNull();
  });

  const peopleLines = () =>
    page(
      [
        line({ id: '1', action: 'people.signed_in', after: {} }),
        line({
          id: '2',
          action: 'people.signed_out',
          after: { ended: 'expired', made_at: '2026-12-13T20:00:00Z' },
        }),
        line({ id: '3', action: 'people.pin_wrong', employeeName: 'Maya', after: {} }),
        line({ id: '4', action: 'people.pin_locked', employeeName: 'Maya', after: {} }),
        line({ id: '5', action: 'people.pin_reset', after: { person: 'Fadi' } }),
        line({ id: '6', action: 'people.override_allowed', after: { asked_by: 20 } }),
        line({ id: '7', action: 'people.override_refused', after: {} }),
        line({ id: '8', action: 'device.terminal_added', after: { register_name: 'Bar' } }),
        line({ id: '9', action: 'device.terminal_removed', after: { register_name: 'Bar' } }),
        line({
          id: '10',
          action: 'device.settings_changed',
          after: { settings: ['theme', 'gift_cards', 'register_reviewers', 'register_flag_limits', 'a_newer_setting'] },
        }),
        line({
          id: '11',
          action: 'device.synced_late',
          after: { type: 'expense', made_at: '2026-12-14T06:00:00Z' },
        }),
        line({ id: '12', action: 'people.something_newer', after: {} }),
      ],
      'location'
    );

  it('reads people and device lines as words', async () => {
    fetchHistoryPage.mockResolvedValue(peopleLines());
    renderScreen();
    for (const name of [
      /^Signed in/,
      /^Signed out · .+ on the till/,
      /^Wrong PIN · Maya/,
      /^PIN tried while locked · Maya/,
      /^PIN reset · Fadi/,
      /^Manager PIN accepted/,
      /^Manager PIN refused/,
      /^Register added · Bar/,
      /^Register removed · Bar/,
      /^Settings changed · Default theme, Gift cards, Who reviews flags, Limits for flags, Another setting/,
      /^Reached the server late · .+ on the till/,
      /^Other activity/,
    ]) {
      expect(await screen.findByRole('button', { name })).toBeTruthy();
    }

    fireEvent.click(screen.getByRole('button', { name: /^Signed out/ }));
    const ended = screen.getByRole('region', { name: 'Signed out' });
    expect(within(ended).getByText('The PIN sign-in ran out')).toBeTruthy();
    expect(within(ended).getByText('Time on the till')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /^Settings changed/ }));
    expect(
      within(screen.getByRole('region')).getByText(
        'Default theme, Gift cards, Who reviews flags, Limits for flags, Another setting'
      )
    ).toBeTruthy();
  });

  it('names matched older entries instead of calling them other activity', async () => {
    const actions = ['cash.legacy.linked', 'device.legacy.linked'];
    fetchHistoryPage.mockResolvedValue(
      page(actions.map((action, index) => line({ id: String(index + 1), action, reason: '', after: {} })), 'location')
    );
    renderScreen();
    for (const name of [/^Older cash entry matched/, /^Older till entry matched/]) {
      expect(await screen.findByRole('button', { name })).toBeTruthy();
    }
    expect(screen.queryByRole('button', { name: /^Other activity/ })).toBeNull();
  });

  it('says a refused PIN was tried for someone, never that they tried it', async () => {
    fetchHistoryPage.mockResolvedValue(peopleLines());
    renderScreen();
    const row = await screen.findByRole('button', { name: /^Wrong PIN/ });
    expect(within(row).getAllByText(/Maya/)).toHaveLength(1);
    fireEvent.click(row);
    const detail = screen.getByRole('region', { name: 'Wrong PIN' });
    expect(within(detail).getByText('Chosen employee')).toBeTruthy();
    expect(within(detail).queryByText('Who')).toBeNull();
  });

  it.each(['en', 'ar', 'fr'] as const)('never shows a code in %s', async (language) => {
    await switchLanguage(language);
    fetchHistoryPage.mockResolvedValue(peopleLines());
    renderScreen();
    const rows = await screen.findAllByRole('button', { name: /Rania|Maya/ });
    expect(rows).toHaveLength(12);
    for (const row of rows) {
      fireEvent.click(row);
      const words = `${row.textContent} ${screen.getByRole('region').textContent}`;
      expect(words).not.toMatch(/people[._]|device[._]|history[._]|settings\.|_/);
    }
  });

  it('names goods that arrived, and every flag a manager should check, in words', async () => {
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          id: '1',
          action: 'register.entry.goods_flagged',
          reason: 'purchase_order_exceeded,unit_cost_zero',
          after: { purchase_order_id: '77', flags: ['purchase_order_exceeded', 'unit_cost_zero'] },
        }),
        line({ id: '2', action: 'register.entry.goods_received', reason: '', after: { purchase_order_id: '77' } }),
      ])
    );
    renderScreen();

    const flagged = await screen.findByRole('button', { name: /Delivery flagged for review/ });
    expect(
      within(flagged).getByText('Reason: More than the order still expected, A unit cost of 0')
    ).toBeTruthy();
    expect(screen.getByRole('button', { name: /Goods received/ })).toBeTruthy();
  });

  const flaggedLine = (after: Record<string, unknown>) =>
    line({
      action: 'history.flagged',
      reason: String(after.rule),
      after: { line_id: 91, ...after },
    });

  it('marks a flagged line and says why, without the limit or the raw code', async () => {
    fetchHistoryPage.mockResolvedValue(
      page([
        flaggedLine({ rule: 'voids', void_count: 4 }),
        {
          ...flaggedLine({
            rule: 'short_close',
            amount: '5.01',
            currency: 'USD',
          }),
          id: '12',
        },
        { ...flaggedLine({ rule: 'edit_after_close' }), id: '13' },
      ])
    );
    renderScreen();

    const rows = await screen.findAllByRole('button', {
      name: /Flagged for review/,
    });
    expect(rows).toHaveLength(3);
    for (const row of rows) expect(within(row).getByText('Flagged')).toBeTruthy();
    expect(within(rows[0]).getByText('Reason: Many voids in one shift')).toBeTruthy();
    expect(within(rows[1]).getByText('Reason: Drawer short at close')).toBeTruthy();
    expect(
      within(rows[2]).getByText('Reason: Register entry changed after the shift closed')
    ).toBeTruthy();

    fireEvent.click(rows[0]);
    const detail = screen.getByRole('region', { name: 'Flagged for review' });
    expect(within(detail).getByText('Orders voided')).toBeTruthy();
    expect(within(detail).getByText('4')).toBeTruthy();
    expect(within(detail).queryByText('voids')).toBeNull();
    fireEvent.click(rows[1]);
    expect(within(screen.getByRole('region')).getByText('5.01 USD')).toBeTruthy();
  });

  it.each([
    ['ar' as const, /تنبيه للمراجعة/, 'للمراجعة', /إلغاءات كثيرة في وردية واحدة/],
    ['fr' as const, /Signalé pour vérification/, 'Signalé', /Nombreuses annulations en une seule session/],
  ])('reads a flagged line in %s', async (language, name, badge, reason) => {
    await switchLanguage(language);
    fetchHistoryPage.mockResolvedValue(page([flaggedLine({ rule: 'voids', void_count: 4 })]));
    renderScreen();
    const row = await screen.findByRole('button', { name });
    expect(within(row).getByText(badge)).toBeTruthy();
    expect(within(row).getByText(reason)).toBeTruthy();
  });

  it('says what a swap and a close count were on their lines', async () => {
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          action: 'register.currency.swapped',
          after: {
            out: { amount: '100.00', currency: 'USD' },
            in: { amount: '8950000.00', currency: 'LBP' },
          },
        }),
        line({
          id: '2',
          action: 'session.close.counted',
          after: { currency: 'USD', expected: '100.00', counted: '95.00', difference: '-5.00' },
        }),
      ])
    );
    renderScreen();

    expect(
      await screen.findByRole('button', {
        name: /Currency swapped · 100\.00 USD for 8950000\.00 LBP/,
      })
    ).toBeTruthy();
    const close = screen.getByRole('button', {
      name: /Drawer counted at close · Counted 95\.00 of 100\.00 USD/,
    });
    expect(within(close).getByText(/^\u2212.*5/)).toBeTruthy();
  });

  it.each([
    ['en', 'Expense reviewed by a manager'],
    ['fr', 'Dépense vérifiée par un responsable'],
    ['ar', 'راجع مدير المصروف'],
  ] as const)('names a manager’s review of an expense in %s', async (language, title) => {
    await switchLanguage(language);
    const state = {
      type: 'expense',
      amount: '12.00',
      currency: 'USD',
      review_status: 'pending',
    };
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          action: 'register.entry.reviewed',
          employeeId: '99',
          employeeName: null,
          terminalId: null,
          reason: 'Wrong category',
          before: { ...state, category: 'Cleaning' },
          after: {
            ...state,
            category: 'Food',
            review_status: 'approved',
            reviewed_by: 'Nadia',
          },
        }),
      ])
    );
    renderScreen();
    fireEvent.click(await screen.findByRole('button', { name: new RegExp(title) }));
    const detail = screen.getByRole('region', { name: title });
    expect(within(detail).getByText('Nadia')).toBeTruthy();
    expect(within(detail).getByText('Wrong category')).toBeTruthy();
    expect(within(detail).getByText('Food')).toBeTruthy();
    expect(within(detail).queryByText('approved')).toBeNull();
  });

  it.each([
    ['en', 'Paid in reviewed by a manager', 'None: nobody is named on the entry'],
    ['fr', 'Entrée de caisse vérifiée par un responsable', 'Aucune : personne'],
    ['ar', 'راجع مدير الإيداع النقدي', 'لا يظهر اسم أحد على العملية'],
  ] as const)('names a review by the type of the entry in %s', async (language, title, noPin) => {
    await switchLanguage(language);
    const state = { type: 'cash_in', amount: '12.00', currency: 'USD', without_pin: true };
    fetchHistoryPage.mockResolvedValue(
      page([
        line({
          action: 'register.entry.reviewed',
          reason: null,
          before: { ...state, review_status: 'pending' },
          after: { ...state, review_status: 'approved', reviewed_by: 'Nadia' },
        }),
      ])
    );
    renderScreen();
    fireEvent.click(await screen.findByRole('button', { name: new RegExp(title) }));
    const detail = screen.getByRole('region', { name: title });
    expect(within(detail).getByText(new RegExp(noPin))).toBeTruthy();
  });

  it('keeps the loaded lines when Show more fails, and asks for the same page again', async () => {
    fetchHistoryPage.mockResolvedValueOnce(page([line({})], 'location', 'cursor-2'));
    fetchHistoryPage.mockRejectedValueOnce(new Error('offline'));
    fetchHistoryPage.mockResolvedValue(
      page([line({ id: '2', employeeName: 'Karim' })], 'location')
    );
    renderScreen();

    fireEvent.click(await screen.findByRole('button', { name: 'Show more' }));
    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(screen.getByRole('button', { name: /Paid out/ })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Show more' }));
    expect(await screen.findByText('Karim')).toBeTruthy();
    expect(fetchHistoryPage.mock.calls[2][0]).toMatchObject({ cursor: 'cursor-2' });
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('offers the people on the lines when the staff list cannot be read', async () => {
    fetchLocationStaff.mockRejectedValue(new Error('forbidden'));
    fetchHistoryPage.mockResolvedValue(
      page([line({}), line({ id: '2', employeeId: '43', employeeName: 'Karim' })], 'location')
    );
    renderScreen();

    await screen.findByText('Everyone at this location');
    await waitFor(() => expect(screen.getByRole('option', { name: 'Karim' })).toBeTruthy());
    expect(screen.getByRole('option', { name: 'Rania' })).toBeTruthy();
  });

  it('says so when History cannot load, and retries', async () => {
    fetchHistoryPage.mockRejectedValueOnce(new Error('offline'));
    fetchHistoryPage.mockResolvedValue(page([]));
    renderScreen();

    fireEvent.click(await screen.findByRole('button', { name: 'Try again' }));
    expect(await screen.findByText('Nothing happened here on this day')).toBeTruthy();
  });

  it('reads in Arabic', async () => {
    await switchLanguage('ar');
    fetchHistoryPage.mockResolvedValue(page([line({})]));
    renderScreen();
    expect(await screen.findByRole('button', { name: /صرف نقدي/ })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 1, name: 'السجل' })).toBeTruthy();
  });
});
