import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { toastMock, syncMovement } = vi.hoisted(() => ({
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn() },
  syncMovement: vi.fn(async () => undefined),
}));

vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ title, children }: { title: string; children: React.ReactNode }) => (
    <div>
      <h1>{title}</h1>
      {children}
    </div>
  ),
}));
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash: vi.fn(async () => ({})) }));
vi.mock('../close-session/closeSessionWorkflow', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../close-session/closeSessionWorkflow')>()),
  resolveOpenSessionId: vi.fn(async () => 10),
}));
vi.mock('../cash-drop/cashMovementQueueSync', () => ({ syncCashMovementWithApi: syncMovement }));

import RegisterScreen from './index';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useExpenseCategoryStore } from '../../shared/stores/expenseCategoryStore';
import { switchLanguage } from '../../test/i18n';

function oneCurrency() {
  useTillCurrencyStore.setState({
    base: { code: 'USD', minorUnits: 2, rate: '1' },
    currencies: [{ code: 'USD', minorUnits: 2, rate: '1' }],
    drawerCurrency: 'USD',
    refresh: vi.fn(async () => undefined),
  });
}

describe('RegisterScreen', () => {
  beforeEach(() => {
    oneCurrency();
    useExpenseCategoryStore.setState({ categories: [], refresh: vi.fn(async () => undefined) });
    useTerminalContextStore.setState({ locationId: 4, terminalId: 2 });
    useEmployeeSessionStore.setState({
      employee: { id: '7', name: 'Fadi', operatorToken: 'signed.employee.token' } as never,
    });
    useCashDrawerStore.setState({ sessionId: 10, movements: [], openingFloat: 0 });
  });

  afterEach(async () => {
    cleanup();
    vi.clearAllMocks();
    await switchLanguage('en');
  });

  it('groups the till events and hides the swap while the business takes one currency', () => {
    render(<RegisterScreen />);

    expect(screen.getByRole('heading', { level: 1, name: 'Register' })).toBeTruthy();
    const drawer = screen.getByRole('region', { name: 'Drawer and safe' });
    expect(within(drawer).getByRole('button', { name: /Drop to safe/ })).toBeTruthy();
    expect(within(drawer).getByRole('button', { name: /Top up from safe/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Swap currencies/ })).toBeNull();
  });

  it('offers the swap once the business takes a second currency', () => {
    useTillCurrencyStore.setState({
      currencies: [
        { code: 'USD', minorUnits: 2, rate: '1' },
        { code: 'LBP', minorUnits: 2, rate: '89500' },
      ],
    });
    render(<RegisterScreen />);
    expect(screen.getByRole('button', { name: /Swap currencies/ })).toBeTruthy();
  });

  it('records a top-up as cash in from the safe, with no reason asked', async () => {
    render(<RegisterScreen />);

    fireEvent.click(screen.getByRole('button', { name: /Top up from safe/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '50' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(syncMovement).toHaveBeenCalledWith(
      'paid_in',
      expect.objectContaining({
        source: 'safe',
        amount: 50,
        branch_id: 4,
        session_id: 10,
        employee_id: 7,
        operator_token: 'signed.employee.token',
      }),
    );
    expect(toastMock.success).toHaveBeenCalledWith(expect.stringContaining('Top-up of'));
  });

  it('records cash in from outside without a source', async () => {
    render(<RegisterScreen />);

    fireEvent.click(screen.getByRole('button', { name: /^Cash in/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '20' } });
    fireEvent.change(screen.getByLabelText('Reason'), { target: { value: 'Change from the bank' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    const payload = (syncMovement.mock.calls[0] as unknown[])[1] as Record<string, unknown>;
    expect(payload.source).toBeUndefined();
    expect(payload.reason).toBe('Change from the bank');
  });

  it('names the drawer currency in the toast of a business that takes one currency', async () => {
    useTillCurrencyStore.setState({
      base: { code: 'LBP', minorUnits: 2, rate: '1' },
      currencies: [{ code: 'LBP', minorUnits: 2, rate: '1' }],
      drawerCurrency: 'LBP',
    });
    render(<RegisterScreen />);

    fireEvent.click(screen.getByRole('button', { name: /Top up from safe/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '500000' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(toastMock.success).toHaveBeenCalledTimes(1));
    const shown = String((toastMock.success.mock.calls[0] as unknown[])[0]);
    expect(shown).toMatch(/LBP|ل\.ل/);
    expect(shown).not.toContain('$');
  });

  it('names the change given from a sale in the drawer list', () => {
    useCashDrawerStore.setState({
      movements: [{ id: 'm1', type: 'change', amount: 3, at: '2026-12-15T08:00:00.000Z' }],
    });
    render(<RegisterScreen />);

    const recent = screen.getByRole('region', { name: 'This drawer' });
    expect(within(recent).getByText('Change given')).toBeTruthy();
  });

  it('renders in Arabic', async () => {
    await switchLanguage('ar');
    render(<RegisterScreen />);

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('الصندوق');
    expect(screen.getByRole('button', { name: /إيداع في الخزنة/ })).toBeTruthy();
  });
});
