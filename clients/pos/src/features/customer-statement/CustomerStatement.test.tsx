import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { switchLanguage } from '../../test/i18n';
import type { CustomerStatement, StatementQuery } from './statementApi';

const { flag, shell, fetchCustomerStatement } = vi.hoisted(() => ({
  flag: { on: true },
  shell: { tauri: false },
  fetchCustomerStatement: vi.fn<(query: StatementQuery) => Promise<CustomerStatement>>(),
}));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => flag.on,
}));
vi.mock('../../shared/utils/platform', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../shared/utils/platform')>()),
  isTauri: () => shell.tauri,
}));
vi.mock('./statementApi', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./statementApi')>()),
  fetchCustomerStatement,
}));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ title, subtitle, children }: { title: string; subtitle?: string; children: React.ReactNode }) => (
    <div>
      <h1>{title}</h1>
      <p>{subtitle}</p>
      {children}
    </div>
  ),
}));

import CustomerStatementScreen, { defaultStatementPeriod } from './index';

const rania: CustomerStatement = {
  name: 'Rania Haddad',
  phone: '+961 70 123 456',
  statements: [
    {
      currency: 'USD',
      opening: 8.88,
      closing: 1.88,
      owed: 4.88,
      storeCredit: 3,
      lines: [
        { date: '2026-12-10', kind: 'payment', number: null, method: 'cash', cancelled: false, amount: -4, balance: 4.88 },
        { date: '2026-12-11', kind: 'deposit', number: null, method: 'omt', cancelled: false, amount: -3, balance: 1.88 },
      ],
    },
  ],
};

function open(path = '/customer-statement/14') {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <Routes>
        <Route path="/customer-statement/:customerId" element={<CustomerStatementScreen />} />
        <Route path="/" element={<p>Terminal screen</p>} />
      </Routes>
    </MemoryRouter>
  );
}

describe('CustomerStatementScreen', () => {
  beforeEach(() => {
    flag.on = true;
    shell.tauri = false;
    fetchCustomerStatement.mockReset().mockResolvedValue(rania);
    useTerminalContextStore.setState({ locationId: 3 });
    useEmployeeSessionStore.setState({ employee: null });
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    return switchLanguage('en');
  });

  it('shows the balance, what makes it up and every line', async () => {
    open();
    expect(await screen.findByText('Rania Haddad')).toBeTruthy();
    expect(screen.getAllByText('Owes $1.88')).toHaveLength(2);
    expect(screen.getByText('$4.88 on account, less $3.00 of store credit')).toBeTruthy();
    expect(screen.getByText('Payment, cash')).toBeTruthy();
    expect(screen.getByText('Deposit, OMT')).toBeTruthy();
    expect(fetchCustomerStatement).toHaveBeenCalledWith(
      expect.objectContaining({ locationId: 3, customerId: '14', from: defaultStatementPeriod().from, to: '' })
    );
  });

  it('sends the statement to the customer on WhatsApp', async () => {
    open();
    const link = await screen.findByRole('link', { name: 'Send on WhatsApp' });
    const href = new URL(link.getAttribute('href') ?? '');
    expect(`${href.origin}${href.pathname}`).toBe('https://wa.me/96170123456');
    expect(href.searchParams.get('text')).toContain('Balance: You owe $1.88');
  });

  it('offers only the copy where no outside link can open', async () => {
    shell.tauri = true;
    const writeText = vi.fn<(text: string) => Promise<void>>().mockResolvedValue(undefined);
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } });
    open();
    fireEvent.click(await screen.findByRole('button', { name: 'Copy message' }));
    expect(screen.queryByRole('link', { name: 'Send on WhatsApp' })).toBeNull();
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(expect.stringContaining('Rania Haddad')));
  });

  it('reads again for another period', async () => {
    open();
    fireEvent.change(await screen.findByLabelText('To'), { target: { value: '2026-11-30' } });
    await waitFor(() =>
      expect(fetchCustomerStatement).toHaveBeenLastCalledWith(expect.objectContaining({ to: '2026-11-30' }))
    );
  });

  it('keeps the newer period when an older read answers late', async () => {
    let answerFirst: (value: CustomerStatement) => void = () => undefined;
    fetchCustomerStatement
      .mockReturnValueOnce(new Promise((resolve) => (answerFirst = resolve)))
      .mockResolvedValueOnce({ ...rania, name: 'Newer read' });
    open();
    fireEvent.change(screen.getByLabelText('To'), { target: { value: '2026-11-30' } });
    expect(await screen.findByText('Newer read')).toBeTruthy();
    await act(async () => {
      answerFirst({ ...rania, name: 'Older read' });
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(screen.queryByText('Older read')).toBeNull();
  });

  it('says a failed read failed and tries again', async () => {
    fetchCustomerStatement.mockRejectedValueOnce(
      Object.assign(new Error('Request failed with status 500'), { statusCode: 500 })
    );
    open();
    expect(await screen.findByText('Could not load the statement')).toBeTruthy();
    expect(screen.queryByRole('link', { name: 'Send on WhatsApp' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByText('Rania Haddad')).toBeTruthy();
  });

  it('asks for a shorter period when there is too much for one statement', async () => {
    fetchCustomerStatement.mockRejectedValueOnce(
      Object.assign(new Error('Request failed with status 422'), { statusCode: 422 })
    );
    open();
    expect(await screen.findByText('Too many entries for one statement')).toBeTruthy();
    expect(
      screen.getByText('Choose a shorter period: a later From date or an earlier To date.')
    ).toBeTruthy();
    expect(screen.queryByText('Could not load the statement')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
    fireEvent.change(screen.getByLabelText('To'), { target: { value: '2026-11-30' } });
    expect(await screen.findByText('Rania Haddad')).toBeTruthy();
    expect(screen.queryByText('Too many entries for one statement')).toBeNull();
  });

  it.each([
    ['en', 'This statement does not match Finance', 'Check the customer’s invoices in Finance.', 'Try again', 'Copy message'],
    ['fr', 'Ce relevé ne correspond pas à Finance', 'Vérifiez les factures du client dans Finance.', 'Réessayer', 'Copier le message'],
    ['ar', 'كشف الحساب لا يطابق المالية', 'راجع فواتير العميل في المالية.', 'إعادة المحاولة', 'نسخ الرسالة'],
  ] as const)('never offers to send a statement that does not match Finance (%s)', async (language, title, hint, retry, copy) => {
    await switchLanguage(language);
    fetchCustomerStatement.mockRejectedValueOnce(
      Object.assign(new Error('Request failed with status 409'), { statusCode: 409 })
    );
    open();
    expect(await screen.findByText(title)).toBeTruthy();
    expect(screen.getByText(hint)).toBeTruthy();
    expect(screen.queryByRole('link')).toBeNull();
    expect(screen.queryByRole('button', { name: copy })).toBeNull();
    // Once the invoices are corrected, the same period can be read.
    fireEvent.click(screen.getByRole('button', { name: retry }));
    expect(await screen.findByRole('button', { name: copy })).toBeTruthy();
    expect(screen.queryByText(title)).toBeNull();
  });

  it('names the day of a balance from a period that ended', async () => {
    open();
    expect(await screen.findByText('Rania Haddad')).toBeTruthy();
    expect(screen.queryByText(/^Balance on/)).toBeNull();
    fireEvent.change(screen.getByLabelText('To'), { target: { value: '2025-11-30' } });
    expect(await screen.findByText('Balance on 11/30/2025')).toBeTruthy();
    const link = screen.getByRole('link', { name: 'Send on WhatsApp' });
    const text = new URL(link.getAttribute('href') ?? '').searchParams.get('text');
    expect(text).toContain('Balance on 11/30/2025: You owed $1.88');
    expect(text).not.toContain('You owe $1.88');
  });

  it('marks a line dated later and one cancelled after a payment', async () => {
    const [usd] = rania.statements;
    fetchCustomerStatement.mockResolvedValue({
      ...rania,
      statements: [
        {
          ...usd,
          lines: [
            { date: '2025-12-01', kind: 'order', number: 'A-1', method: null, cancelled: true, amount: 4, balance: 4 },
            { date: '2100-01-05', kind: 'invoice', number: 'INV-2', method: null, cancelled: false, amount: 9, balance: 13 },
          ],
        },
      ],
    });
    open();
    expect(await screen.findByText('Order A-1, cancelled after a payment')).toBeTruthy();
    expect(screen.getByText('1/5/2100, dated later')).toBeTruthy();
    expect(screen.getByText('12/1/2025')).toBeTruthy();
  });

  it('reads nothing while the flag is off', () => {
    flag.on = false;
    open();
    expect(screen.getByText('Terminal screen')).toBeTruthy();
    expect(fetchCustomerStatement).not.toHaveBeenCalled();
  });
});
