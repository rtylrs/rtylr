// @vitest-environment happy-dom
import React from 'react';
import { render, screen, waitFor, fireEvent } from '@testing-library/react';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18n } from '../../shared/testing/i18n';

const { matchReconcileMock, toastMock, permissions } = vi.hoisted(() => ({
  matchReconcileMock: vi.fn(),
  toastMock: { success: vi.fn(), error: vi.fn() },
  permissions: { granted: new Set<string>() },
}));

const transactions = [
  {
    id: 'tx-1',
    matched: false,
    description: 'Acme payment',
    amount: 500,
    currency: 'EUR',
    date: '2026-08-01',
    category: 'Sales',
  },
  {
    id: 'tx-2',
    matched: false,
    description: 'Globex payment',
    amount: 1200,
    date: '2026-08-02',
    category: 'Sales',
  },
  {
    id: 'tx-3',
    matched: false,
    description: 'Initech payment',
    amount: 750,
    date: '2026-08-03',
    category: 'Sales',
  },
];

const invoices = [
  { id: 'inv-1', invoiceNumber: 'INV-1', clientName: 'Acme', total: 500 },
  { id: 'inv-2', invoiceNumber: 'INV-2', clientName: 'Globex', total: 1200 },
  { id: 'inv-3', invoiceNumber: 'INV-3', clientName: 'Initech', total: 750 },
];

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

vi.mock('motion/react', () => ({
  motion: { div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div> },
}));

vi.mock('sonner', () => ({ toast: toastMock }));

// Keep the real unwrap/error-normalisation shape out of the way; the calls
// under test are the hook's sequencing of successful and failed matches.
vi.mock('@voxire/api', () => ({
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
  unwrap: (result: Promise<unknown>) => result,
}));

vi.mock('../../shared/hooks/useBankAccounts', () => ({
  useBankAccounts: () => ({ data: [{ id: 'acct-1' }], isLoading: false, isError: false }),
  useBankTransactions: () => ({ data: transactions, isLoading: false, isError: false }),
}));

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children?: React.ReactNode }) => <a>{children}</a>,
}));

vi.mock('../../shared/hooks/queries/useInvoices', () => ({
  useListInvoices: () => ({ data: { invoices } }),
}));

vi.mock('../../shared/services/financeApi', () => ({
  financeApi: { matchReconcile: matchReconcileMock },
}));

vi.mock('../../shared/components/PageHeader', () => ({
  default: ({ actions }: { actions?: React.ReactNode }) => <div>{actions}</div>,
}));

vi.mock('../../shared/components/MoneyDisplay', () => ({
  default: ({ amount, currency }: { amount: number; currency?: string }) => (
    <span data-currency={currency}>{amount}</span>
  ),
}));

vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: (selector: (state: { user: null }) => unknown) => selector({ user: null }),
}));

vi.mock('../../shared/lib/financePermissions', () => ({
  canFinancePermission: (permission: string) => permissions.granted.has(permission),
}));

import Reconcile from './Reconcile';

// i18next is deliberately not mocked so the assertions also prove the locale
// keys resolve (see Quotes.test.tsx and rtylr#1269).
beforeAll(async () => {
  await initTestI18n('en');
});

const clickAutoMatch = (): void => {
  fireEvent.click(screen.getByRole('button', { name: /Auto-match all/ }));
};

describe('Reconcile auto-match', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    permissions.granted = new Set(['finance:reconciliation:view', 'finance:reconciliation:manage']);
  });

  it('keeps matches that already landed when a later reconcile call fails', async () => {
    let failGlobexOnce = true;
    matchReconcileMock.mockImplementation((transactionId: string) => {
      if (transactionId === 'tx-2' && failGlobexOnce) {
        failGlobexOnce = false;
        return Promise.reject(new Error('500'));
      }
      return Promise.resolve(undefined);
    });

    render(<Reconcile />);
    clickAutoMatch();

    // tx-1 was accepted by the server before tx-2 failed, so it must leave
    // the unmatched list instead of being silently hidden until reload.
    await waitFor(() => expect(screen.queryByText('Acme payment')).not.toBeInTheDocument());
    expect(screen.getByText('Globex payment')).toBeInTheDocument();
    expect(screen.getByText('Initech payment')).toBeInTheDocument();
    expect(matchReconcileMock).toHaveBeenNthCalledWith(1, 'tx-1', 'inv-1');
    expect(matchReconcileMock).toHaveBeenNthCalledWith(2, 'tx-2', 'inv-2');
    expect(matchReconcileMock).toHaveBeenCalledTimes(2);
    expect(toastMock.error).toHaveBeenCalledWith('Auto-match failed');

    // Retrying must not re-send the match the server already persisted.
    clickAutoMatch();
    await waitFor(() =>
      expect(screen.getByText('All transactions reconciled.')).toBeInTheDocument()
    );
    expect(matchReconcileMock).toHaveBeenCalledTimes(4);
    expect(matchReconcileMock).toHaveBeenNthCalledWith(3, 'tx-2', 'inv-2');
    expect(matchReconcileMock).toHaveBeenNthCalledWith(4, 'tx-3', 'inv-3');
  });
});

describe('Reconcile permissions', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('shows transactions to a viewer without any way to match them', () => {
    permissions.granted = new Set(['finance:reconciliation:view']);

    render(<Reconcile />);

    expect(screen.getByText('500')).toHaveAttribute('data-currency', 'EUR');

    expect(screen.getByText('Acme payment')).toBeInTheDocument();
    expect(
      screen.getByText(
        'You can see transactions waiting to be matched. Matching them needs permission to manage reconciliation.'
      )
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Auto-match all/ })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /INV-1/ })).not.toBeInTheDocument();
  });

  it('lets a manager match a transaction to an invoice', async () => {
    permissions.granted = new Set(['finance:reconciliation:view', 'finance:reconciliation:manage']);
    matchReconcileMock.mockResolvedValue(undefined);

    render(<Reconcile />);
    // The loose amount filter offers INV-1 under several cards; the first is Acme's.
    fireEvent.click(screen.getAllByRole('button', { name: /INV-1 - Acme/ })[0]);

    await waitFor(() => expect(matchReconcileMock).toHaveBeenCalledWith('tx-1', 'inv-1'));
    expect(screen.getByRole('button', { name: /Auto-match all/ })).toBeInTheDocument();
  });
});

// Every Reconcile message is translated, not just the page: French users saw
// English toasts when a match landed or failed.
describe('Reconcile messages in French', () => {
  beforeAll(async () => {
    await initTestI18n('fr');
  });

  afterAll(async () => {
    await initTestI18n('en');
  });

  beforeEach(() => {
    vi.clearAllMocks();
    permissions.granted = new Set(['finance:reconciliation:view', 'finance:reconciliation:manage']);
  });

  it('confirms a match with the invoice the user picked', async () => {
    matchReconcileMock.mockResolvedValue(undefined);
    render(<Reconcile />);

    fireEvent.click(screen.getAllByRole('button', { name: /INV-1 - Acme/ })[0]);

    await waitFor(() =>
      expect(toastMock.success).toHaveBeenCalledWith('Transaction rapprochée avec INV-1 - Acme')
    );
  });

  it('reports a failed match and a failed auto-match in French', async () => {
    matchReconcileMock.mockRejectedValue(new Error('500'));
    render(<Reconcile />);

    fireEvent.click(screen.getAllByRole('button', { name: /INV-1 - Acme/ })[0]);
    await waitFor(() =>
      expect(toastMock.error).toHaveBeenCalledWith('Échec du rapprochement de la transaction')
    );

    fireEvent.click(screen.getByRole('button', { name: /Tout rapprocher/ }));
    await waitFor(() =>
      expect(toastMock.error).toHaveBeenCalledWith('Échec du rapprochement automatique')
    );
  });
});
