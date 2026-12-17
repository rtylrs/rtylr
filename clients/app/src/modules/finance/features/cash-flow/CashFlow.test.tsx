import React from 'react';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import CashFlow from './CashFlow';
import { initTestI18n } from '../../shared/testing/i18n';

const { cashFlowMock } = vi.hoisted(() => ({
  cashFlowMock: vi.fn(),
}));

vi.mock('./useCashFlow', () => ({
  useCashFlow: (options: unknown) => cashFlowMock(options),
}));

vi.mock('../../shared/lib/settings', () => ({
  useSettings: (select: (s: { currency: string }) => unknown) => select({ currency: 'USD' }),
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

vi.mock('motion/react', () => ({
  motion: { div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div> },
}));

vi.mock('../../shared/components/PageHeader', () => ({
  default: ({ actions }: { actions?: React.ReactNode }) => <div>{actions}</div>,
}));

vi.mock('../../shared/components/MoneyDisplay', () => ({
  default: ({ amount }: { amount: number }) => <span>{amount}</span>,
}));
vi.mock('../../shared/components/CashFlowChart', () => ({
  default: () => <div data-testid="cash-flow-chart" />,
}));

beforeAll(async () => {
  await initTestI18n('en');
});

describe('CashFlow query states', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders a skeleton instead of zero-valued cards while loading', () => {
    cashFlowMock.mockReturnValue({
      data: undefined,
      isPending: true,
      isError: false,
      isFetching: true,
      refetch: vi.fn(),
    });

    render(<CashFlow />);

    expect(screen.getByRole('status')).toHaveAttribute('aria-label', 'Loading');
    expect(screen.queryByText('Total inflow')).not.toBeInTheDocument();
    expect(screen.queryByTestId('cash-flow-chart')).not.toBeInTheDocument();
  });

  it('renders a retryable failure instead of zero-valued cards', () => {
    cashFlowMock.mockReturnValue({
      data: undefined,
      isPending: false,
      isError: true,
      isFetching: false,
      refetch: vi.fn(),
    });

    render(<CashFlow />);

    expect(screen.getByRole('alert')).toHaveTextContent('Something went wrong. Please try again.');
    expect(screen.queryByText('Total inflow')).not.toBeInTheDocument();
    expect(screen.queryByTestId('cash-flow-chart')).not.toBeInTheDocument();
  });

  it('lets the reader try again after a failure, and shows it as a live button', () => {
    const refetch = vi.fn();
    cashFlowMock.mockReturnValue({
      data: undefined,
      isPending: false,
      isError: true,
      isFetching: false,
      refetch,
    });

    render(<CashFlow />);
    const button = screen.getByRole('button', { name: 'Refresh' });
    expect(button).toBeEnabled();
    // Muted text on a grey fill is how a switched-off button looks.
    expect(button.style.color).not.toBe('var(--hub-text-muted)');
    fireEvent.click(button);
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it('offers the button again when the connection drops after a first failure', () => {
    const refetch = vi.fn();
    cashFlowMock.mockReturnValue({
      data: undefined,
      isPending: true,
      isError: false,
      isPaused: true,
      failureCount: 1,
      isFetching: false,
      refetch,
    });

    render(<CashFlow />);
    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it.each([
    ['en', 'You don’t have access to this report'],
    ['ar', 'ليس لديك صلاحية للوصول إلى هذا التقرير'],
    ['fr', 'Vous n’avez pas accès à ce rapport'],
  ])('says in %s that access is missing when the request is refused', async (lang, title) => {
    await initTestI18n(lang);
    cashFlowMock.mockReturnValue({
      data: undefined,
      error: { status: 403, code: 'FORBIDDEN', message: 'refused' },
      isPending: false,
      isError: true,
      isFetching: false,
      refetch: vi.fn(),
    });

    render(<CashFlow />);
    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent(title);
    expect(within(alert).getByRole('button')).toBeEnabled();
    await initTestI18n('en');
    expect(alert).not.toHaveTextContent('Something went wrong');
  });

  it('asks for the period the reader picks', () => {
    cashFlowMock.mockReturnValue({ data: [], isPending: false, isError: false });

    render(<CashFlow />);
    expect(cashFlowMock).toHaveBeenLastCalledWith({ period: 'month' });

    fireEvent.click(screen.getByRole('tab', { name: 'This quarter' }));
    expect(cashFlowMock).toHaveBeenLastCalledWith({ period: 'quarter' });
    fireEvent.click(screen.getByRole('tab', { name: 'This year' }));
    expect(cashFlowMock).toHaveBeenLastCalledWith({ period: 'year' });
  });

  it('says why the chart is empty instead of drawing a flat line', () => {
    cashFlowMock.mockReturnValue({
      data: [{ month: '2026-10-01', inflow: 0, outflow: 0 }],
      isPending: false,
      isError: false,
    });

    render(<CashFlow />);

    expect(screen.getByText(/No money in or out this month/)).toBeInTheDocument();
    expect(screen.queryByTestId('cash-flow-chart')).not.toBeInTheDocument();
  });
});
