import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

const { toastMock } = vi.hoisted(() => ({
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn() },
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

const fetchSessionCash = vi.hoisted(() => vi.fn());
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash }));

import CashDropScreen from './index';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { switchLanguage } from '../../test/i18n';

describe('CashDropScreen', () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it.each([
    { openingFloat: null, cashReadable: true },
    { openingFloat: 123, cashReadable: false },
  ])('hides unverified drawer amounts %j', (state) => {
    useCashDrawerStore.setState({
      ...state, movements: [{ id: 'm1', type: 'drop', amount: 45, at: '2026-12-15T08:00:00.000Z' }],
    });
    useTillCurrencyStore.setState({ refresh: vi.fn(async () => undefined) });
    fetchSessionCash.mockRejectedValue(new Error('offline'));
    render(<CashDropScreen />);
    expect(screen.queryByText(/^Opening float$/, { selector: 'div' })).toBeNull();
    expect(screen.queryByText(/expected cash/i)).toBeNull();
    if (!state.cashReadable) expect(screen.queryByText(/45\.00/)).toBeNull();
  });

  it("starts on the session's own currency as the server counts it, not the base", async () => {
    // A USD business whose Beirut location keeps its drawer in lira.
    useTillCurrencyStore.setState({
      base: { code: 'USD', minorUnits: 2, rate: '1' },
      currencies: [
        { code: 'USD', minorUnits: 2, rate: '1' },
        { code: 'LBP', minorUnits: 2, rate: '89500' },
      ],
      drawerCurrency: null,
    });
    // Reading the session's cash remembers its currency (pinned in
    // sessionCash.test.ts); the screen starts on it once it arrives.
    fetchSessionCash.mockImplementation(async () => {
      useTillCurrencyStore.setState({ drawerCurrency: 'LBP' });
      return { currency: 'LBP', otherCurrencies: [] };
    });
    render(<CashDropScreen />);

    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'LBP' }).getAttribute('aria-pressed')).toBe('true'),
    );
    expect(screen.getByRole('button', { name: 'USD' }).getAttribute('aria-pressed')).toBe('false');
    expect(fetchSessionCash).toHaveBeenCalled();
    useTillCurrencyStore.getState().clear();
  });

  it('labels the drawer actions in English', () => {
    useCashDrawerStore.setState({ cashReadable: true, movements: [] });
    fetchSessionCash.mockRejectedValue(new Error('offline'));
    render(<CashDropScreen />);

    expect(screen.queryByRole('button', { name: /Opening float/i })).toBeNull();
    expect(screen.getByRole('button', { name: 'Cash drop' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Paid out' })).toBeTruthy();
    expect(screen.getByText('None yet')).toBeTruthy();
  });

  it('renders in Arabic and translates the workflow validation error', async () => {
    await switchLanguage('ar');
    fetchSessionCash.mockRejectedValue(new Error('offline'));

    render(<CashDropScreen />);

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('السحب النقدي والصرف النقدي');
    expect(screen.getByRole('button', { name: 'صرف نقدي' })).toBeTruthy();
    expect(screen.getByPlaceholderText('السبب')).toBeTruthy();

    // No terminal or employee is set, so the workflow rejects in English.
    fireEvent.click(screen.getByRole('button', { name: 'تسجيل' }));
    await waitFor(() =>
      expect(toastMock.error).toHaveBeenCalledWith(
        'اختر الجهاز وسجّل الدخول قبل تسجيل الحركات النقدية.',
      ),
    );
  });
});
