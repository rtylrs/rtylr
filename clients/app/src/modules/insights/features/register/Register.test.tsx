import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18n } from '../../shared/testUtils/i18nTestSetup';
import type {
  CashOutReportData,
  CashOutReportParams,
  DrawerDifferencesReportData,
  RegisterLocationOption,
} from '../../shared/hooks/queries/useInsightsRegister';
import Register from './Register';

initTestI18n();

const mocks = vi.hoisted(() => ({
  useRegisterLocations: vi.fn(),
  useRegisterCashOut: vi.fn(),
  useRegisterDrawerDifferences: vi.fn(),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('../../shared/hooks/queries/useInsightsRegister', () => ({
  useRegisterLocations: mocks.useRegisterLocations,
  useRegisterCashOut: mocks.useRegisterCashOut,
  useRegisterDrawerDifferences: mocks.useRegisterDrawerDifferences,
}));

const sampleLocations: RegisterLocationOption[] = [
  { id: '10', name: 'Hamra Cafe', isActive: true, currency: 'USD' },
  { id: '11', name: 'Salmiya Branch', isActive: true, currency: 'KWD' },
];

const sampleReport: CashOutReportData = {
  from: '2026-12-01',
  to: '2026-12-15',
  timezone: 'Asia/Beirut',
  groupBy: 'type',
  entryCount: 4,
  totals: [
    { currency: 'KWD', amount: '1.625', minorUnits: 3 },
    { currency: 'USD', amount: '25.50', minorUnits: 2 },
  ],
  baseTotals: [{ currency: 'USD', amount: '29.56', minorUnits: 2 }],
  missingBaseAmountCount: 2,
  groups: [
    {
      key: 'cash_out',
      label: 'cash_out',
      isUnassigned: false,
      entryCount: 3,
      totals: [
        { currency: 'KWD', amount: '1.250', minorUnits: 3 },
        { currency: 'USD', amount: '25.50', minorUnits: 2 },
      ],
      baseTotals: [{ currency: 'USD', amount: '29.56', minorUnits: 2 }],
      missingBaseAmountCount: 1,
    },
    {
      key: 'petty_expense_future',
      label: 'petty_expense_future',
      isUnassigned: false,
      entryCount: 1,
      totals: [{ currency: 'KWD', amount: '0.375', minorUnits: 3 }],
      baseTotals: [],
      missingBaseAmountCount: 1,
    },
  ],
  pagination: {
    page: 1,
    limit: 20,
    total: 25,
    totalPages: 2,
    hasNext: true,
    hasPrev: false,
  },
};

const sampleDrawerReport: DrawerDifferencesReportData = {
  from: '2026-12-01',
  to: '2026-12-15',
  timezone: 'Asia/Beirut',
  countedSessionsCount: 4,
  openSessionsExcluded: 1,
  uncountedSessionsExcluded: 2,
  uncountedCurrencyCountsExcluded: 1,
  totals: [
    {
      currency: 'KWD',
      minorUnits: 3,
      overAmount: '0.000',
      shortAmount: '0.375',
      netAmount: '-0.375',
      overCount: 0,
      shortCount: 1,
      exactCount: 1,
    },
    {
      currency: 'USD',
      minorUnits: 2,
      overAmount: '10.00',
      shortAmount: '6.75',
      netAmount: '3.25',
      overCount: 1,
      shortCount: 2,
      exactCount: 0,
    },
  ],
  cashiers: [
    {
      cashierKey: 'user:881001',
      cashierName: 'Rania Khoury',
      isUnassigned: false,
      sessionCount: 2,
      currencies: [
        {
          currency: 'KWD',
          minorUnits: 3,
          overAmount: '0.000',
          shortAmount: '0.375',
          netAmount: '-0.375',
          overCount: 0,
          shortCount: 1,
          exactCount: 0,
        },
        {
          currency: 'USD',
          minorUnits: 2,
          overAmount: '10.00',
          shortAmount: '4.50',
          netAmount: '5.50',
          overCount: 1,
          shortCount: 1,
          exactCount: 0,
        },
      ],
    },
    {
      cashierKey: 'unassigned',
      cashierName: '',
      isUnassigned: true,
      sessionCount: 1,
      currencies: [
        {
          currency: 'USD',
          minorUnits: 2,
          overAmount: '0.00',
          shortAmount: '2.25',
          netAmount: '-2.25',
          overCount: 0,
          shortCount: 1,
          exactCount: 0,
        },
      ],
    },
  ],
  pagination: {
    page: 1,
    limit: 20,
    total: 2,
    totalPages: 1,
    hasNext: false,
    hasPrev: false,
  },
};

describe('Register Insights page', () => {
  const refetchCashOut = vi.fn();
  const refetchDrawer = vi.fn();
  const refetchLocations = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.useRegisterLocations.mockReturnValue({
      data: sampleLocations,
      isLoading: false,
      isError: false,
      refetch: refetchLocations,
    });
    mocks.useRegisterCashOut.mockReturnValue({
      data: sampleReport,
      isLoading: false,
      isError: false,
      refetch: refetchCashOut,
    });
    mocks.useRegisterDrawerDifferences.mockReturnValue({
      data: sampleDrawerReport,
      isLoading: false,
      isError: false,
      refetch: refetchDrawer,
    });
  });

  it('renders separate currency totals with 3 decimals for KWD, base totals, missing count, and unknown types', () => {
    render(<Register />);

    expect(screen.getByRole('heading', { name: 'Register' })).toBeInTheDocument();
    expect(screen.getByText('Time zone: Asia/Beirut')).toBeInTheDocument();
    expect(screen.getByText('KWD 1.625')).toBeInTheDocument();
    expect(screen.getAllByText('USD 25.50').length).toBeGreaterThan(0);
    expect(screen.getAllByText('USD 29.56').length).toBeGreaterThan(0);
    expect(
      screen.getByText(
        '2 entries have no recorded base amount and are excluded from the base total.'
      )
    ).toBeInTheDocument();
    // Unknown future type is never dropped and renders a readable fallback label.
    expect(screen.getByText('Petty expense future')).toBeInTheDocument();
    expect(screen.getByText('KWD 0.375')).toBeInTheDocument();
  });

  it('renders unassigned fallback labels for category, supplier and location groupings', () => {
    mocks.useRegisterCashOut.mockImplementation((params: CashOutReportParams) => ({
      data: {
        ...sampleReport,
        groupBy: params.groupBy,
        groups: [
          {
            key: '0',
            label: '',
            isUnassigned: true,
            entryCount: 1,
            totals: [{ currency: 'USD', amount: '10.00', minorUnits: 2 }],
            baseTotals: [],
            missingBaseAmountCount: 1,
          },
        ],
        pagination: { page: 1, limit: 20, total: 1, totalPages: 1, hasNext: false, hasPrev: false },
      },
      isLoading: false,
      isError: false,
      refetch: refetchCashOut,
    }));

    render(<Register />);

    fireEvent.click(screen.getByRole('tab', { name: 'By category' }));
    expect(screen.getByText('No category')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: 'By supplier' }));
    expect(screen.getByText('No supplier')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: 'By location' }));
    expect(screen.getByText('No location')).toBeInTheDocument();
  });

  it('passes location filter and pagination changes to the query hook', () => {
    render(<Register />);

    fireEvent.change(screen.getByLabelText('Location'), { target: { value: '11' } });
    fireEvent.click(screen.getByRole('button', { name: 'Next' }));

    const lastCall = mocks.useRegisterCashOut.mock.calls.at(-1)?.[0] as CashOutReportParams;
    expect(lastCall.locationId).toBe('11');
    expect(lastCall.page).toBe(2);
  });

  it('shows an error state rather than an empty report when loading fails', () => {
    mocks.useRegisterCashOut.mockReturnValue({
      data: undefined,
      isLoading: false,
      isError: true,
      refetch: refetchCashOut,
    });

    render(<Register />);

    expect(screen.getByText('Failed to load the register cash out report.')).toBeInTheDocument();
    expect(screen.queryByText('No cash out entries in this range')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(refetchCashOut).toHaveBeenCalledTimes(1);
  });

  it('shows the empty state when there are no cash out entries', () => {
    mocks.useRegisterCashOut.mockReturnValue({
      data: {
        ...sampleReport,
        entryCount: 0,
        totals: [],
        baseTotals: [],
        missingBaseAmountCount: 0,
        groups: [],
        pagination: { page: 1, limit: 20, total: 0, totalPages: 0, hasNext: false, hasPrev: false },
      },
      isLoading: false,
      isError: false,
      refetch: refetchCashOut,
    });

    render(<Register />);

    expect(screen.getByText('No cash out entries in this range')).toBeInTheDocument();
  });

  it('renders drawer differences with separate over, short, net, 3-decimal KWD, exclusions, and unknown cashier fallback', () => {
    render(<Register />);

    expect(
      screen.getByRole('heading', { name: 'Drawer differences by cashier' })
    ).toBeInTheDocument();
    expect(screen.getByText('4 counted sessions')).toBeInTheDocument();
    expect(
      screen.getByText('1 open session is not closed yet and was left out.')
    ).toBeInTheDocument();
    expect(
      screen.getByText('2 closed sessions had no cash count and were left out.')
    ).toBeInTheDocument();
    expect(screen.getAllByText('-KWD 0.375').length).toBeGreaterThan(0);
    expect(screen.getAllByText('+USD 10.00').length).toBeGreaterThan(0);
    expect(screen.getByText('-USD 6.75')).toBeInTheDocument();
    expect(screen.getByText('+USD 3.25')).toBeInTheDocument();
    expect(screen.getByText('Rania Khoury')).toBeInTheDocument();
    expect(screen.getByText('Unknown cashier')).toBeInTheDocument();
  });

  it('shows drawer differences error state distinctly from empty state', () => {
    mocks.useRegisterDrawerDifferences.mockReturnValue({
      data: undefined,
      isLoading: false,
      isError: true,
      refetch: refetchDrawer,
    });

    render(<Register />);

    expect(screen.getByText('Failed to load the drawer differences report.')).toBeInTheDocument();
    expect(screen.queryByText('No counted session closes in this range')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(refetchDrawer).toHaveBeenCalledTimes(1);
  });
});
