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

vi.mock('react-chartjs-2', () => ({
  Line: () => null,
  Bar: ({ data }: { data: { labels: string[] } }) => <p>{data.labels.join(', ')}</p>,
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

  it('names every source missing from any figure, once, and nothing when all loaded', () => {
    const { rerender } = render(<Revenue />);
    expect(screen.queryByRole('status')).not.toBeInTheDocument();

    mocks.useRevenueByApp.mockReturnValue({
      data: { byApp: [], missingSources: ['finance', 'pos'] },
      isLoading: false,
      refetch: refetchByApp,
    });
    mocks.useRevenueComparison.mockReturnValue({
      data: { thisPeriod: 0, lastPeriod: 0, deltaPct: 0, missingSources: ['pos'] },
      isLoading: false,
    });
    rerender(<Revenue />);

    expect(screen.getByRole('status')).toHaveTextContent(
      'Revenue on this page is incomplete. These could not be loaded: POS sales · invoices.'
    );
    // The three figures and the split by app.
    expect(screen.getAllByText('Some sales could not be loaded')).toHaveLength(4);
    expect(screen.queryByText('No revenue in this period')).not.toBeInTheDocument();
  });

  it('shows an error with a retry, not zeros, for a part that failed to load', () => {
    const refetchComparison = vi.fn();
    const failed = { data: undefined, isLoading: false, isError: true };
    mocks.useRevenueByApp.mockReturnValue({ ...failed, refetch: refetchByApp });
    mocks.useRevenueComparison.mockReturnValue({ ...failed, refetch: refetchComparison });
    render(<Revenue />);

    expect(screen.queryByText('$0.00')).not.toBeInTheDocument();
    expect(screen.queryByText('No revenue breakdown yet')).not.toBeInTheDocument();
    for (const retry of screen.getAllByRole('button', { name: /try again|retry/i })) {
      fireEvent.click(retry);
    }
    expect(refetchComparison).toHaveBeenCalledTimes(1);
    expect(refetchByApp).toHaveBeenCalledTimes(1);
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

  it('names each app the way the rest of the Portal does', () => {
    mocks.useRevenueByApp.mockReturnValue({
      data: {
        byApp: ['pos', 'finance', 'erp', 'crm'].map((app) => ({ app, amountMinorUnits: 100 })),
      },
      isLoading: false,
      refetch: refetchByApp,
    });
    render(<Revenue />);

    expect(screen.getByText('POS, Finance, Operations, CRM')).toBeInTheDocument();
  });

  it('shows the id of an app it has no name for', () => {
    mocks.useRevenueByApp.mockReturnValue({
      data: { byApp: [{ app: 'kiosk', amountMinorUnits: 100 }] },
      isLoading: false,
      refetch: refetchByApp,
    });
    render(<Revenue />);

    expect(screen.getByText('kiosk')).toBeInTheDocument();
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
