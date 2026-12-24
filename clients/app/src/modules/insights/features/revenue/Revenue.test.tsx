import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18n } from '../../shared/testUtils/i18nTestSetup';
import Revenue from './Revenue';

initTestI18n();

const mocks = vi.hoisted(() => ({
  useRevenueSeries: vi.fn(),
  useRevenueByApp: vi.fn(),
  useRevenueComparison: vi.fn(),
  useInsightsSettings: vi.fn(),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('../../shared/hooks/queries/useRevenue', () => ({
  useRevenueSeries: mocks.useRevenueSeries,
  useRevenueByApp: mocks.useRevenueByApp,
  useRevenueComparison: mocks.useRevenueComparison,
}));

vi.mock('../../shared/hooks/queries/useInsightsSettings', () => ({
  useInsightsSettings: mocks.useInsightsSettings,
}));

describe('Revenue empty states', () => {
  const refetchTrend = vi.fn();
  const refetchByApp = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.useRevenueSeries.mockReturnValue({
      data: { series: [] },
      isLoading: false,
      isError: false,
      refetch: refetchTrend,
    });
    mocks.useRevenueByApp.mockReturnValue({
      data: { byApp: [] },
      isLoading: false,
      refetch: refetchByApp,
    });
    mocks.useRevenueComparison.mockReturnValue({
      data: { thisPeriod: 0, lastPeriod: 0, deltaPct: 0 },
      isLoading: false,
    });
    mocks.useInsightsSettings.mockReturnValue({ data: { defaultCurrency: 'USD' } });
  });

  it('shows a distinct title, description and working refresh action for the revenue trend', () => {
    render(<Revenue />);

    expect(screen.getByText('No revenue trend yet')).toBeInTheDocument();
    expect(
      screen.getByText('Revenue data will appear here once transactions are recorded.')
    ).toBeInTheDocument();

    fireEvent.click(screen.getAllByRole('button', { name: 'Refresh' })[0]);
    expect(refetchTrend).toHaveBeenCalledTimes(1);
  });

  it('shows a distinct title, description and working refresh action for the by-app breakdown', () => {
    render(<Revenue />);

    expect(screen.getByText('No revenue breakdown yet')).toBeInTheDocument();
    expect(
      screen.getByText(
        'A breakdown by app will appear once revenue comes in from more than one app.'
      )
    ).toBeInTheDocument();

    fireEvent.click(screen.getAllByRole('button', { name: 'Refresh' })[1]);
    expect(refetchByApp).toHaveBeenCalledTimes(1);
  });

  it('treats a range of zero days and zero apps as empty, not as a flat chart', () => {
    mocks.useRevenueSeries.mockReturnValue({
      data: { series: [{ date: '2026-12-01', amountMinorUnits: 0 }] },
      isLoading: false,
      isError: false,
      refetch: refetchTrend,
    });
    mocks.useRevenueByApp.mockReturnValue({
      data: { byApp: [{ app: 'pos', amountMinorUnits: 0, pct: 0 }] },
      isLoading: false,
      refetch: refetchByApp,
    });

    const { container } = render(<Revenue />);

    expect(screen.getByText('No revenue trend yet')).toBeInTheDocument();
    expect(screen.getByText('No revenue breakdown yet')).toBeInTheDocument();
    expect(screen.getByText('No revenue in this period')).toBeInTheDocument();
    expect(screen.getByText('No revenue in the period before')).toBeInTheDocument();
    expect(container).not.toHaveTextContent('$0');
    expect(container).not.toHaveTextContent('0.0%');
  });

  it('does not claim 0% growth when there was nothing before', () => {
    mocks.useRevenueComparison.mockReturnValue({
      data: { thisPeriod: 5000, lastPeriod: 0, deltaPct: 0 },
      isLoading: false,
    });

    render(<Revenue />);

    expect(screen.getByText('No earlier revenue to compare with')).toBeInTheDocument();
    expect(screen.getAllByText('$50.00')).toHaveLength(2);
  });
});
