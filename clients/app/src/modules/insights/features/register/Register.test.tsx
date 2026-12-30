import React from 'react';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18n } from '../../shared/testUtils/i18nTestSetup';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../shared/stores/userStore';
import type {
  CashOutReportData,
  CashOutReportParams,
  DrawerDifferencesReportData,
  DrawerDifferencesReportParams,
  RegisterLocationOption,
  WasteCostReportData,
  WasteCostReportParams,
} from '../../shared/hooks/queries/useInsightsRegister';
import Register from './Register';

initTestI18n();

const mocks = vi.hoisted(() => ({
  useRegisterLocations: vi.fn(),
  useRegisterCashOut: vi.fn(),
  useRegisterDrawerDifferences: vi.fn(),
  useRegisterWasteCost: vi.fn(),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('@tanstack/react-router', () => ({
  Link: ({
    to,
    search,
    children,
  }: {
    to: string;
    search: Record<string, string>;
    children: React.ReactNode;
  }) => <a href={`${to}?${new URLSearchParams(search)}`}>{children}</a>,
}));

vi.mock('../../shared/hooks/queries/useInsightsRegister', () => ({
  useRegisterLocations: mocks.useRegisterLocations,
  useRegisterCashOut: mocks.useRegisterCashOut,
  useRegisterDrawerDifferences: mocks.useRegisterDrawerDifferences,
  useRegisterWasteCost: mocks.useRegisterWasteCost,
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
  const refetchWaste = vi.fn();
  const refetchLocations = vi.fn();

  const sampleWasteReport: WasteCostReportData = {
    from: '2026-12-01',
    to: '2026-12-15',
    timezone: 'Asia/Beirut',
    groupBy: 'product',
    entryCount: 4,
    totals: [
      { currency: 'KWD', amount: '1.875', minorUnits: 3 },
      { currency: 'USD', amount: '19.25', minorUnits: 2 },
    ],
    isEstimated: true,
    costLayerEntryCount: 2,
    fallbackProductCostEntryCount: 1,
    missingCostEntryCount: 1,
    groups: [
      {
        key: '101',
        label: 'Arabica Beans',
        isUnassigned: false,
        unit: 'kg',
        entryCount: 2,
        quantity: '3.5',
        totals: [{ currency: 'USD', amount: '19.25', minorUnits: 2 }],
        missingCostEntryCount: 0,
        estimatedEntryCount: 2,
      },
      {
        key: '102',
        label: 'Green Cardamom',
        isUnassigned: false,
        unit: 'kg',
        entryCount: 1,
        quantity: '1.5',
        totals: [{ currency: 'KWD', amount: '1.875', minorUnits: 3 }],
        missingCostEntryCount: 0,
        estimatedEntryCount: 1,
      },
      {
        key: 'unassigned',
        label: '',
        isUnassigned: true,
        entryCount: 1,
        quantity: '4',
        totals: [],
        missingCostEntryCount: 1,
        estimatedEntryCount: 0,
      },
    ],
    pagination: { page: 1, limit: 20, total: 3, totalPages: 1, hasNext: false, hasPrev: false },
  };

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
    mocks.useRegisterWasteCost.mockReturnValue({
      data: sampleWasteReport,
      isLoading: false,
      isError: false,
      refetch: refetchWaste,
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

  describe('the link to the till History', () => {
    const link = () => screen.queryByRole('link', { name: 'Open Till history for these dates' });
    const signIn = (effectiveAccess: ReturnType<typeof createEffectiveAccess>) =>
      useUserStore.setState({ user: { id: 10, businessId: 1, effectiveAccess } });
    afterEach(() => useUserStore.setState({ user: null }));

    it('carries the days and location of the report', () => {
      signIn(createEffectiveAccess('pos', { isOwner: true }));
      render(<Register />);
      expect(link()).toHaveAttribute('href', '/audit/till?from=2026-12-01&to=2026-12-15');
      fireEvent.change(screen.getByLabelText('Location'), { target: { value: '11' } });
      expect(link()).toHaveAttribute(
        'href',
        '/audit/till?from=2026-12-01&to=2026-12-15&location=11'
      );
    });

    it('is not offered for a location outside the grant, nor to a cashier', () => {
      const manager = createEffectiveAccess('pos', { permissions: ['pos:history:view'] });
      manager.apps[0].permissionScopes['pos:history:view'] = [
        { scopeType: 'pos_location', scopeId: '10' },
      ];
      signIn(manager);
      const { unmount } = render(<Register />);
      fireEvent.change(screen.getByLabelText('Location'), { target: { value: '10' } });
      expect(link()).toBeVisible();
      fireEvent.change(screen.getByLabelText('Location'), { target: { value: '11' } });
      expect(link()).toBeNull();
      unmount();

      signIn(createEffectiveAccess('pos', { permissions: ['pos:register:use'] }));
      render(<Register />);
      expect(link()).toBeNull();
    });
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

    const cashOutTabs = screen.getByRole('tablist', { name: 'Group cash out by' });
    fireEvent.click(within(cashOutTabs).getByRole('tab', { name: 'By location' }));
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

  it('renders estimated waste cost with 3-decimal KWD, cost basis notices, unassigned fallback, and grouping toggle', () => {
    mocks.useRegisterWasteCost.mockImplementation((params: WasteCostReportParams) => ({
      data:
        params.groupBy === 'location'
          ? {
              ...sampleWasteReport,
              groupBy: 'location',
              groups: [
                {
                  key: 'unassigned',
                  label: '',
                  isUnassigned: true,
                  entryCount: 1,
                  totals: [{ currency: 'USD', amount: '19.25', minorUnits: 2 }],
                  missingCostEntryCount: 0,
                  estimatedEntryCount: 1,
                },
              ],
            }
          : sampleWasteReport,
      isLoading: false,
      isError: false,
      refetch: refetchWaste,
    }));

    render(<Register />);

    expect(screen.getByRole('heading', { name: 'Waste cost' })).toBeInTheDocument();
    expect(screen.getByText('Estimated')).toBeInTheDocument();
    expect(
      screen.getByText('2 entries were estimated from historical inventory cost layers.')
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "1 entry used today's product cost price because no cost layer was recorded."
      )
    ).toBeInTheDocument();
    expect(
      screen.getByText('1 waste entry has no unit cost set and is excluded from currency totals.')
    ).toBeInTheDocument();
    expect(screen.getAllByText('KWD 1.875').length).toBeGreaterThan(0);
    expect(screen.getAllByText('USD 19.25').length).toBeGreaterThan(0);
    expect(screen.getByText('Arabica Beans')).toBeInTheDocument();
    expect(screen.getByText('3.5 kg')).toBeInTheDocument();
    expect(screen.getByText('No product')).toBeInTheDocument();
    expect(screen.getByText('No cost set')).toBeInTheDocument();

    const wasteTabs = screen.getByRole('tablist', { name: 'Group waste cost' });
    fireEvent.click(wasteTabs.querySelectorAll('[role="tab"]')[1]);
    expect(screen.getByText('No location')).toBeInTheDocument();
  });

  it('shows waste cost error state distinctly from empty state', () => {
    mocks.useRegisterWasteCost.mockReturnValue({
      data: undefined,
      isLoading: false,
      isError: true,
      refetch: refetchWaste,
    });

    render(<Register />);

    expect(screen.getByText('Failed to load the waste cost report.')).toBeInTheDocument();
    expect(screen.queryByText('No wasted stock in this range')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(refetchWaste).toHaveBeenCalledTimes(1);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('uses server business-timezone defaults initially and computes presets in the business reporting time zone', () => {
    vi.useFakeTimers();
    // 2026-11-30 22:30 UTC is 2026-12-01 00:30 in Asia/Beirut (new month!).
    vi.setSystemTime(new Date('2026-11-30T22:30:00Z'));

    render(<Register />);

    // Initial request leaves from/to empty so the server resolves them in Asia/Beirut.
    const firstCashOutCall = mocks.useRegisterCashOut.mock.calls[0]?.[0] as CashOutReportParams;
    expect(firstCashOutCall.from).toBe('');
    expect(firstCashOutCall.to).toBe('');
    // Inputs display the server-resolved business dates.
    expect(screen.getByLabelText('From')).toHaveValue('2026-12-01');
    expect(screen.getByLabelText('To')).toHaveValue('2026-12-15');

    fireEvent.click(screen.getByRole('button', { name: 'This month' }));
    const afterThisMonth = mocks.useRegisterCashOut.mock.calls.at(-1)?.[0] as CashOutReportParams;
    expect(afterThisMonth.from).toBe('2026-12-01');
    expect(afterThisMonth.to).toBe('2026-12-01');

    fireEvent.click(screen.getByRole('button', { name: 'Last 7 days' }));
    const afterLast7 = mocks.useRegisterCashOut.mock.calls.at(-1)?.[0] as CashOutReportParams;
    expect(afterLast7.from).toBe('2026-11-25');
    expect(afterLast7.to).toBe('2026-12-01');
  });

  it('shows a neutral prompt instead of empty states across all three sections on an inverted date range', () => {
    mocks.useRegisterCashOut.mockImplementation(
      (_params: CashOutReportParams, enabled: boolean) => ({
        data: enabled ? sampleReport : undefined,
        isLoading: false,
        isError: false,
        refetch: refetchCashOut,
      })
    );
    mocks.useRegisterDrawerDifferences.mockImplementation(
      (_params: DrawerDifferencesReportParams, enabled: boolean) => ({
        data: enabled ? sampleDrawerReport : undefined,
        isLoading: false,
        isError: false,
        refetch: refetchDrawer,
      })
    );
    mocks.useRegisterWasteCost.mockImplementation(
      (_params: WasteCostReportParams, enabled: boolean) => ({
        data: enabled ? sampleWasteReport : undefined,
        isLoading: false,
        isError: false,
        refetch: refetchWaste,
      })
    );

    render(<Register />);

    fireEvent.change(screen.getByLabelText('From'), { target: { value: '2026-12-20' } });
    fireEvent.change(screen.getByLabelText('To'), { target: { value: '2026-12-10' } });

    expect(screen.getByRole('alert')).toHaveTextContent(
      'Start date must be on or before the end date.'
    );
    expect(
      screen.getAllByText('Select a valid date range above to view this report.')
    ).toHaveLength(3);
    expect(screen.queryByText('No cash out entries in this range')).not.toBeInTheDocument();
    expect(screen.queryByText('No counted session closes in this range')).not.toBeInTheDocument();
    expect(screen.queryByText('No wasted stock in this range')).not.toBeInTheDocument();
  });

  it('never fires a stale page-2 request when filters or grouping change across all three sections', () => {
    const multiPagePagination = {
      page: 1,
      limit: 20,
      total: 40,
      totalPages: 2,
      hasNext: true,
      hasPrev: false,
    };
    mocks.useRegisterCashOut.mockImplementation((params: CashOutReportParams) => ({
      data: { ...sampleReport, pagination: { ...multiPagePagination, page: params.page } },
      isLoading: false,
      isError: false,
      refetch: refetchCashOut,
    }));
    mocks.useRegisterDrawerDifferences.mockImplementation(
      (params: DrawerDifferencesReportParams) => ({
        data: { ...sampleDrawerReport, pagination: { ...multiPagePagination, page: params.page } },
        isLoading: false,
        isError: false,
        refetch: refetchDrawer,
      })
    );
    mocks.useRegisterWasteCost.mockImplementation((params: WasteCostReportParams) => ({
      data: { ...sampleWasteReport, pagination: { ...multiPagePagination, page: params.page } },
      isLoading: false,
      isError: false,
      refetch: refetchWaste,
    }));

    render(<Register />);

    // Move all three sections to page 2.
    const nextButtons = screen.getAllByRole('button', { name: 'Next' });
    expect(nextButtons).toHaveLength(3);
    for (const btn of nextButtons) {
      fireEvent.click(btn);
    }

    mocks.useRegisterCashOut.mockClear();
    mocks.useRegisterDrawerDifferences.mockClear();
    mocks.useRegisterWasteCost.mockClear();

    // Switch Cash Out grouping A -> B -> A without clicking pagination -> must always query page 1.
    fireEvent.click(screen.getByRole('tab', { name: 'By supplier' }));
    for (const [params] of mocks.useRegisterCashOut.mock.calls as [CashOutReportParams][]) {
      if (params.groupBy === 'supplier') {
        expect(params.page).toBe(1);
      }
    }
    mocks.useRegisterCashOut.mockClear();
    fireEvent.click(screen.getByRole('tab', { name: 'By type' }));
    expect(mocks.useRegisterCashOut).toHaveBeenCalled();
    for (const [params] of mocks.useRegisterCashOut.mock.calls as [CashOutReportParams][]) {
      expect(params.groupBy).toBe('type');
      expect(params.page).toBe(1);
    }

    // Switch Waste Cost grouping A -> B -> A without clicking pagination -> must always query page 1.
    const wasteTabs = screen.getByRole('tablist', { name: 'Group waste cost' });
    fireEvent.click(within(wasteTabs).getByRole('tab', { name: 'By location' }));
    for (const [params] of mocks.useRegisterWasteCost.mock.calls as [WasteCostReportParams][]) {
      if (params.groupBy === 'location') {
        expect(params.page).toBe(1);
      }
    }
    mocks.useRegisterWasteCost.mockClear();
    fireEvent.click(within(wasteTabs).getByRole('tab', { name: 'By product' }));
    expect(mocks.useRegisterWasteCost).toHaveBeenCalled();
    for (const [params] of mocks.useRegisterWasteCost.mock.calls as [WasteCostReportParams][]) {
      expect(params.groupBy).toBe('product');
      expect(params.page).toBe(1);
    }

    // Move all sections to page 2 again, then change Location filter A -> B -> A -> ALL THREE must query page 1.
    const nextAgain = screen.getAllByRole('button', { name: 'Next' });
    for (const btn of nextAgain) {
      fireEvent.click(btn);
    }
    mocks.useRegisterCashOut.mockClear();
    mocks.useRegisterDrawerDifferences.mockClear();
    mocks.useRegisterWasteCost.mockClear();

    fireEvent.change(screen.getByLabelText('Location'), { target: { value: '11' } });
    for (const [params] of mocks.useRegisterCashOut.mock.calls as [CashOutReportParams][]) {
      expect(params.locationId).toBe('11');
      expect(params.page).toBe(1);
    }
    for (const [params] of mocks.useRegisterDrawerDifferences.mock.calls as [
      DrawerDifferencesReportParams,
    ][]) {
      expect(params.locationId).toBe('11');
      expect(params.page).toBe(1);
    }
    for (const [params] of mocks.useRegisterWasteCost.mock.calls as [WasteCostReportParams][]) {
      expect(params.locationId).toBe('11');
      expect(params.page).toBe(1);
    }

    mocks.useRegisterCashOut.mockClear();
    mocks.useRegisterDrawerDifferences.mockClear();
    mocks.useRegisterWasteCost.mockClear();

    fireEvent.change(screen.getByLabelText('Location'), { target: { value: '' } });
    expect(mocks.useRegisterCashOut).toHaveBeenCalled();
    expect(mocks.useRegisterDrawerDifferences).toHaveBeenCalled();
    expect(mocks.useRegisterWasteCost).toHaveBeenCalled();
    for (const [params] of mocks.useRegisterCashOut.mock.calls as [CashOutReportParams][]) {
      expect(params.locationId).toBeUndefined();
      expect(params.page).toBe(1);
    }
    for (const [params] of mocks.useRegisterDrawerDifferences.mock.calls as [
      DrawerDifferencesReportParams,
    ][]) {
      expect(params.locationId).toBeUndefined();
      expect(params.page).toBe(1);
    }
    for (const [params] of mocks.useRegisterWasteCost.mock.calls as [WasteCostReportParams][]) {
      expect(params.locationId).toBeUndefined();
      expect(params.page).toBe(1);
    }
  });

  it('updates displayed default dates when a later server response resolves a newer range', () => {
    mocks.useRegisterCashOut.mockImplementation((params: CashOutReportParams) => ({
      data: {
        ...sampleReport,
        from: params.locationId === '11' ? '2026-12-02' : '2026-12-01',
        to: params.locationId === '11' ? '2026-12-16' : '2026-12-15',
      },
      isLoading: false,
      isError: false,
      refetch: refetchCashOut,
    }));

    render(<Register />);
    expect(screen.getByLabelText('From')).toHaveValue('2026-12-01');
    expect(screen.getByLabelText('To')).toHaveValue('2026-12-15');

    fireEvent.change(screen.getByLabelText('Location'), { target: { value: '11' } });
    expect(screen.getByLabelText('From')).toHaveValue('2026-12-02');
    expect(screen.getByLabelText('To')).toHaveValue('2026-12-16');
  });
});
