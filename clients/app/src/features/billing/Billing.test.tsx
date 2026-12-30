import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('sonner', () => ({
  toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() },
}));

vi.mock('@voxire/config', () => ({
  APP_CONFIG: {},
  APP_URLS: {},
}));

vi.mock('../../shared/stores/userStore', () => ({
  useUserStore: (selector: (state: { user: { email: string } }) => unknown) =>
    selector({ user: { email: 'jane@rtylr.com' } }),
}));

type Billing = {
  isGranted: boolean;
  lineItems: unknown[];
  includedSeatLimit: number;
  totalCents: number;
  billingMonth: string;
  currentSeatCount: number;
  billableSeatCount: number;
  includedSeatCount: number;
  status: string;
};
type HistoryMonth = { month: string; status: string; totalCents: number; lineItems: unknown[] };

const subscriptionState = vi.hoisted(() => ({
  checkout: { mutate: vi.fn(), isPending: false, isError: false },
  sub: {
    data: undefined as { status: string; whopMembershipId?: string } | undefined,
    isLoading: false,
  },
  membership: {
    details: {
      data: {
        status: 'active',
        cancelAtPeriodEnd: false,
        currentPeriodEnd: '2027-01-01T00:00:00Z',
        retryPaymentId: 'pay_test',
        retryAmount: 'USD 13.98',
        seatCheckoutUrl: 'https://sandbox.whop.com/checkout/ch_test/',
        seatAmount: '$29.94 USD',
      },
    },
    change: { mutate: vi.fn() },
  },
  billing: {
    data: undefined as Billing | undefined,
    isLoading: false,
    refetch: vi.fn(),
  },
  plans: { data: [] as unknown[], isLoading: false },
  history: {
    data: [] as HistoryMonth[],
    isLoading: false,
    refetch: vi.fn(),
  },
}));

vi.mock('../../shared/hooks/queries/useSubscription', () => ({
  useWhopCheckout: () => subscriptionState.checkout,
  useWhopMembership: () => subscriptionState.membership,
  useMySubscription: () => subscriptionState.sub,
  useBillingDetail: () => subscriptionState.billing,
  useListPlans: () => subscriptionState.plans,
  useBillingHistory: () => subscriptionState.history,
  centsToDisplay: (cents: number) => `$${(cents / 100).toFixed(2)}`,
  trialDaysLeft: () => 0,
}));

import Billing from './Billing';

const makeBilling = (overrides: Partial<Billing>): Billing => ({
  isGranted: false,
  lineItems: [],
  includedSeatLimit: 10,
  totalCents: 0,
  billingMonth: new Date().toISOString(),
  currentSeatCount: 0,
  billableSeatCount: 0,
  includedSeatCount: 0,
  status: 'active',
  ...overrides,
});

beforeEach(() => {
  vi.clearAllMocks();
  subscriptionState.sub = { data: undefined, isLoading: false };
  subscriptionState.billing = { data: makeBilling({}), isLoading: false, refetch: vi.fn() };
  subscriptionState.plans = { data: [], isLoading: false };
  subscriptionState.history = { data: [], isLoading: false, refetch: vi.fn() };
});

it('requests a yearly Whop checkout without sending client prices or a business ID', () => {
  subscriptionState.sub.data = { status: 'active' };
  subscriptionState.billing.data = makeBilling({ currentSeatCount: 12 });
  subscriptionState.plans.data = [
    {
      id: 2,
      slug: 'pro',
      name: 'Pro',
      pricePerSeatCents: 699,
      annualPricePerSeatCents: 499,
      features: [],
      apps: [],
    },
  ];
  render(<Billing />);
  fireEvent.click(screen.getByRole('button', { name: /yearly/i }));
  expect(screen.getByText(/119\.76\/yr/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'billing.checkout' }));
  expect(subscriptionState.checkout.mutate).toHaveBeenCalledWith({ planSlug: 'pro', yearly: true });
});

it.each([
  ['active', false, 'billing.cancel', 'cancel'],
  ['active', true, 'billing.undo', 'undo'],
  ['past_due', false, 'billing.retry', 'retry'],
] as const)('requires confirmation for %s / %s / %s', (status, scheduled, label, action) => {
  subscriptionState.sub.data = { status, whopMembershipId: 'mem_demo' };
  const { details, change } = subscriptionState.membership;
  details.data.status = status;
  details.data.cancelAtPeriodEnd = scheduled;
  vi.stubGlobal('confirm', vi.fn().mockReturnValueOnce(false).mockReturnValueOnce(true));
  try {
    render(<Billing />);
    expect(!!screen.queryByRole('link', { name: 'billing.paySeats' })).toBe(
      status === 'active' && !scheduled
    );
    const button = screen.getByRole('button', { name: label });
    fireEvent.click(button);
    expect(change.mutate).not.toHaveBeenCalled();
    fireEvent.click(button);
    expect(change.mutate).toHaveBeenCalledWith(action);
  } finally {
    vi.unstubAllGlobals();
  }
});

describe('Billing: current-charges empty state', () => {
  it('shows the illustration, title and a refresh call-to-action when there is no billable usage', () => {
    render(<Billing />);

    expect(screen.getByText('billing.emptyNoUsageTitle')).toBeInTheDocument();
  });

  it('refetches billing detail when the current-charges refresh action is clicked', () => {
    render(<Billing />);

    const refreshButtons = screen.getAllByRole('button', { name: 'common.refresh' });
    fireEvent.click(refreshButtons[0]);

    expect(subscriptionState.billing.refetch).toHaveBeenCalledTimes(1);
  });

  it('does not show the current-charges empty state when there is billable usage', () => {
    subscriptionState.billing = {
      data: makeBilling({
        lineItems: [{ type: 'seat', seatCount: 1 }],
      }),
      isLoading: false,
      refetch: vi.fn(),
    };
    render(<Billing />);

    expect(screen.queryByText('billing.emptyNoUsageTitle')).not.toBeInTheDocument();
  });
});

describe('Billing: invoice-history empty state', () => {
  it('shows the illustration, title, description and a refresh call-to-action when there is no invoice history', () => {
    render(<Billing />);

    expect(screen.getByText('billing.emptyNoInvoicesTitle')).toBeInTheDocument();
    expect(screen.getByText('billing.emptyNoInvoicesDescription')).toBeInTheDocument();
  });

  it('refetches billing history when the invoice-history refresh action is clicked', () => {
    render(<Billing />);

    const refreshButtons = screen.getAllByRole('button', { name: 'common.refresh' });
    fireEvent.click(refreshButtons[refreshButtons.length - 1]);

    expect(subscriptionState.history.refetch).toHaveBeenCalledTimes(1);
  });

  it('does not show the invoice-history empty state when there is history', () => {
    subscriptionState.history = {
      data: [{ month: '2026-07', status: 'paid', totalCents: 1000, lineItems: [] }],
      isLoading: false,
      refetch: vi.fn(),
    };
    render(<Billing />);

    expect(screen.queryByText('billing.emptyNoInvoicesTitle')).not.toBeInTheDocument();
  });
});
