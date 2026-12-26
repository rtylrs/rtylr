import React from 'react';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useSettingsStore } from '../../shared/stores/settingsStore';

const { navigateMock, useDaySummaryMock } = vi.hoisted(() => ({
  navigateMock: vi.fn(),
  useDaySummaryMock: vi.fn(),
}));

vi.mock('react-router-dom', () => ({
  useNavigate: () => navigateMock,
}));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({
    title,
    subtitle,
    actions,
    children,
  }: {
    title: string;
    subtitle?: string;
    actions?: React.ReactNode;
    children: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      {subtitle && <p>{subtitle}</p>}
      <div>{actions}</div>
      <div>{children}</div>
    </div>
  ),
}));

vi.mock('./useDaySummary', () => ({
  useDaySummary: () => useDaySummaryMock(),
}));

import DaySummaryScreen from './index';
import { switchLanguage } from '../../test/i18n';

describe('DaySummaryScreen', () => {
  beforeEach(() => {
    navigateMock.mockReset();
    useDaySummaryMock.mockReturnValue({
      loading: false,
      error: null,
      summary: {
        date: '2026-12-05',
        grossSales: 2.5,
        netSales: 2.5,
        taxCollected: 0,
        tips: 0,
        refunds: 0,
        voids: 0,
        orderCount: 1,
        averageTicket: 2.5,
        cashDrops: 0,
        openingFloat: 50,
        closingCash: 52.5,
      },
    });
    useRegisterSessionStore.setState({
      status: 'open',
      activeSession: { id: 10, openingFloat: 50, openedAt: '2026-12-05T08:00:00Z' },
    });
    useSettingsStore.setState({
      features: { ...useSettingsStore.getState().features, cashDrawer: true },
    });
  });

  afterEach(cleanup);

  it('shows separate Register totals for the same type in different currencies', () => {
    const { summary } = useDaySummaryMock();
    useDaySummaryMock.mockReturnValue({ summary: { ...summary, movementTotals: [
      { currency: 'USD', kind: 'expense', paymentMethod: 'cash', amount: '7.250' },
      { currency: 'LBP', kind: 'expense', paymentMethod: 'cash', amount: '10000.100' },
    ] } });
    render(<DaySummaryScreen />);
    expect(screen.getAllByText('Expense')).toHaveLength(2);
    expect(screen.getByText('USD 7.25')).toBeTruthy();
    expect(screen.getByText('LBP 10,000.1')).toBeTruthy();
  });

  it('shows every figure of a lira session in lira, never with a dollar sign', () => {
    useDaySummaryMock.mockReturnValue({
      loading: false,
      error: null,
      summary: {
        date: '2026-12-05',
        currency: 'LBP',
        grossSales: 447500,
        netSales: 447500,
        taxCollected: 0,
        tips: 0,
        refunds: 0,
        voids: 0,
        orderCount: 1,
        averageTicket: 447500,
        cashDrops: 0,
        openingFloat: 895000,
        closingCash: 1342500,
        expectedCashSource: 'server',
        cashSalesAllRegisters: 447500,
      },
    });
    const { container } = render(<DaySummaryScreen />);

    expect(container.textContent).not.toContain('$');
    expect(container.textContent).toMatch(/LBP\s?1,342,500/);
  });

  it('shows Close register and Cash drop actions when a session is open', () => {
    render(<DaySummaryScreen />);

    fireEvent.click(screen.getByRole('button', { name: 'Close register' }));
    expect(navigateMock).toHaveBeenCalledWith('/close-session');

    fireEvent.click(screen.getByRole('button', { name: 'Cash drop' }));
    expect(navigateMock).toHaveBeenCalledWith('/cash-drop');
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('highlights a leftover session from a previous day with a direct close control', () => {
    useRegisterSessionStore.setState({
      status: 'open',
      activeSession: { id: 10, openingFloat: 50, openedAt: '2026-11-26T12:00:00Z' },
    });

    render(<DaySummaryScreen />);

    const notice = screen.getByRole('status');
    expect(notice.textContent).toContain('2026-11-26');
    fireEvent.click(screen.getByRole('button', { name: 'Close & count' }));
    expect(navigateMock).toHaveBeenCalledWith('/close-session');
  });

  it('shows Open register after the register session has been closed', () => {
    useRegisterSessionStore.setState({ status: 'none', activeSession: null });

    render(<DaySummaryScreen />);

    expect(screen.queryByRole('button', { name: 'Close register' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Open register' }));
    expect(navigateMock).toHaveBeenCalledWith('/');
  });

  it('shows only verified local estimates when business totals are unavailable', () => {
    useDaySummaryMock.mockReturnValue({
      loading: false, error: 'Failed to fetch',
      summary: { openingFloat: 50, closingCash: 55, cashDrops: 2, expectedCashSource: 'device', currency: 'KWD' },
    });
    render(<DaySummaryScreen />);
    expect(screen.getByText('Expected cash, this device (offline)')).toBeTruthy();
    expect(screen.getByText(/KWD\s?55\.000/)).toBeTruthy();
    expect(screen.queryByText(/all registers/i)).toBeNull();
    expect(screen.queryByText('Gross sales')).toBeNull();
  });

  it('renders the summary in Arabic', async () => {
    await switchLanguage('ar');

    render(<DaySummaryScreen />);

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('ملخص اليوم');
    expect(screen.getByRole('button', { name: 'إغلاق الصندوق' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'سحب نقدي' })).toBeTruthy();
    expect(screen.getByText('إجمالي المبيعات')).toBeTruthy();
    expect(screen.queryByText('Gross sales')).toBeNull();
  });
});
