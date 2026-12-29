import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Bills from './Bills';
import { FinanceSettingsReadyContext } from '../../shared/lib/financeSettingsReady';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

/**
 * Bulk mark-as-paid. rtylr#944.
 *
 * The reported symptom was a green success toast on a flow that always failed.
 * The cause was narrower and worse than the report: useBills maps
 * `vendor: b.description` and exposes no `description` field, so payAll's
 * `(b as Record<string, unknown>).description` was always undefined and every
 * request carried `description: ''` against a `@required` field. Nothing could
 * ever succeed, and had it succeeded it would have blanked the stored
 * description, which is where the vendor name lives.
 */

const bill = {
  id: '7',
  supplier: '42',
  supplierName: 'Acme Corp',
  vendor: 'Acme Corp invoice for March',
  description: 'Acme Corp invoice for March',
  amount: 1250,
  currency: 'EUR',
  status: 'unpaid',
  dueDate: '2026-09-30',
};

/** A one-off bill: no supplier record, so no supplier id to send. */
const oneOffBill = {
  ...bill,
  id: '8',
  supplier: '',
  supplierName: 'Corner shop',
  vendor: 'Stationery, cash',
  description: 'Stationery, cash',
};

const {
  useBillsMock,
  mutateAsyncMock,
  toastMock,
  useErpReceivedPurchaseOrdersMock,
  useUserStoreMock,
  timezoneMock,
} = vi.hoisted(() => ({
  timezoneMock: vi.fn(),
  useBillsMock: vi.fn(),
  mutateAsyncMock: vi.fn(),
  toastMock: { success: vi.fn(), error: vi.fn(), warning: vi.fn() },
  useErpReceivedPurchaseOrdersMock: vi.fn(),
  useUserStoreMock: vi.fn(),
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('motion/react', () => ({
  motion: { div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div> },
}));
vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));
vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('@voxire/ui', () => ({ EmptyState: () => null }));

vi.mock('./useBills', () => ({ useBills: useBillsMock, BILLS_PAGE_SIZE: 50 }));
vi.mock('../../../../shared/hooks/queries/useBusinesses', () => ({
  useBusinessTimezone: timezoneMock,
}));
vi.mock('../../shared/hooks/queries/useBills', () => ({
  useCreateBill: () => ({ mutate: vi.fn(), isPending: false }),
  useUpdateBill: () => ({ mutateAsync: mutateAsyncMock, isPending: false }),
}));
vi.mock('../../shared/hooks/queries/useErpReceivedPurchaseOrders', () => ({
  useErpReceivedPurchaseOrders: useErpReceivedPurchaseOrdersMock,
}));
vi.mock('../../shared/hooks/queries/useErpSuppliers', () => ({
  useErpSuppliers: () => ({ data: null }),
}));
vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: Object.assign(useUserStoreMock, {
    getState: () => ({ user: { effectiveAccess: undefined } }),
  }),
}));
vi.mock('../../shared/lib/settings', () => ({
  useSettings: () => ({ settings: { currency: 'USD' } }),
}));
vi.mock('../../shared/components/PageHeader', () => ({
  default: ({ actions }: { actions?: React.ReactNode }) => <div>{actions}</div>,
}));
vi.mock('../../shared/components/MoneyDisplay', () => ({
  default: ({ amount, currency }: { amount?: number; currency?: string }) => (
    <span data-currency={currency}>{amount}</span>
  ),
}));
vi.mock('../../shared/components/Skeleton', () => ({ SkeletonRow: () => null }));
vi.mock('../../shared/components/Modal', () => ({
  default: ({
    open,
    footer,
    children,
  }: React.PropsWithChildren<{ open?: boolean; footer?: React.ReactNode }>) =>
    open ? (
      <div role="dialog">
        {children}
        {footer}
      </div>
    ) : null,
}));
vi.mock('../../shared/components/CurrencyInput', () => ({ default: () => null }));

/** Select every row, then press the bulk pay control. */
async function selectAllAndPay(): Promise<void> {
  const boxes = screen.getAllByRole('checkbox');
  for (const box of boxes) fireEvent.click(box);
  const payButton = await screen.findByRole('button', { name: /bills\.paySelected|Pay selected/i });
  fireEvent.click(payButton);
  const confirm = screen.getByRole('button', { name: 'financeBills.recordPayment' });
  expect(confirm).toBeDisabled();
  fireEvent.change(screen.getByRole('combobox'), { target: { value: 'bank_transfer' } });
  fireEvent.change(screen.getByLabelText('financeBills.paidOn'), {
    target: { value: '2025-04-12' },
  });
  fireEvent.click(confirm);
}

describe('Bills bulk mark-as-paid (rtylr#944)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    timezoneMock.mockReturnValue({ data: 'UTC', isLoading: false });
    const access = createEffectiveAccess('finance', {
      permissions: ['finance:bills:view', 'finance:bills:manage'],
    });
    useUserStoreMock.mockImplementation(
      (selector: (state: { user: { effectiveAccess: unknown } }) => unknown) =>
        selector({ user: { effectiveAccess: access } })
    );
    useErpReceivedPurchaseOrdersMock.mockReturnValue({ data: [] });
    mutateAsyncMock.mockResolvedValue({ message: 'ok' });
    useBillsMock.mockReturnValue({ data: [bill], isLoading: false });
  });

  it.each([
    ['America/New_York', '2026-04-11', '2026-04-12'],
    ['invalid', '2026-04-12', '2026-04-13'],
    ['', '2026-04-12', '2026-04-13'],
  ])('limits payment dates to the business day in %s', (zone, today, tomorrow) => {
    vi.useFakeTimers({ toFake: ['Date'] });
    try {
      vi.setSystemTime(new Date('2026-04-12T01:00:00Z'));
      timezoneMock.mockReturnValue({ data: zone, isLoading: false });
      render(<Bills />);
      fireEvent.click(screen.getAllByRole('checkbox')[0]);
      fireEvent.click(screen.getByRole('button', { name: /paySelected/i }));
      const date = screen.getByLabelText('financeBills.paidOn');
      expect(date).toHaveValue(today);
      expect(date).toHaveAttribute('max', today);
      fireEvent.change(screen.getByRole('combobox'), { target: { value: 'cash' } });
      const confirm = screen.getByRole('button', { name: 'financeBills.recordPayment' });
      expect(confirm).toBeEnabled();
      fireEvent.change(date, { target: { value: tomorrow } });
      expect(confirm).toBeDisabled();
      fireEvent.click(confirm);
      expect(mutateAsyncMock).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });

  it('round-trips the stored description instead of blanking it', async () => {
    render(<Bills />);
    await selectAllAndPay();

    await waitFor(() => expect(mutateAsyncMock).toHaveBeenCalledTimes(1));
    const sent = mutateAsyncMock.mock.calls[0][0];
    // The field is @required, and it carries the vendor name. An empty string
    // both fails validation and destroys data.
    expect(sent.body.description).toBe(bill.description);
    expect(sent.body).toMatchObject({ paymentMethod: 'bank_transfer', paidOn: '2025-04-12' });
  });

  it('shows each bill in its own currency', () => {
    render(<Bills />);

    expect(screen.getByText('1250')).toHaveAttribute('data-currency', 'EUR');
  });

  it('keeps the stored currency rather than assuming USD', async () => {
    render(<Bills />);
    await selectAllAndPay();

    await waitFor(() => expect(mutateAsyncMock).toHaveBeenCalledTimes(1));
    expect(mutateAsyncMock.mock.calls[0][0].body.currency).toBe('EUR');
  });

  it('omits supplierId for a one-off bill rather than sending an empty string', async () => {
    useBillsMock.mockReturnValue({ data: [oneOffBill], isLoading: false });
    render(<Bills />);
    await selectAllAndPay();

    await waitFor(() => expect(mutateAsyncMock).toHaveBeenCalledTimes(1));
    const body = mutateAsyncMock.mock.calls[0][0].body;
    // The contract is explicit: "Callers must not invent a value: a bill with no
    // known supplier records none." An empty string fails the int64 regex.
    expect(body.supplierId).toBeUndefined();
    expect(Object.prototype.hasOwnProperty.call(body, 'supplierId')).toBe(false);
  });

  it('sends the supplier id when the bill has one', async () => {
    render(<Bills />);
    await selectAllAndPay();

    await waitFor(() => expect(mutateAsyncMock).toHaveBeenCalledTimes(1));
    expect(mutateAsyncMock.mock.calls[0][0].body.supplierId).toBe('42');
  });

  it('does not claim success when the update fails', async () => {
    mutateAsyncMock.mockRejectedValue(new Error('invalid request'));
    render(<Bills />);
    await selectAllAndPay();

    await waitFor(() => expect(mutateAsyncMock).toHaveBeenCalledTimes(1));
    // The defect this test exists for: a green toast on a flow that failed.
    expect(toastMock.success).not.toHaveBeenCalled();
    expect(toastMock.error).toHaveBeenCalled();
  });

  it('reports a partial result rather than a clean success', async () => {
    useBillsMock.mockReturnValue({ data: [bill, oneOffBill], isLoading: false });
    mutateAsyncMock
      .mockResolvedValueOnce({ message: 'ok' })
      .mockRejectedValueOnce(new Error('invalid request'));
    render(<Bills />);
    await selectAllAndPay();

    await waitFor(() => expect(mutateAsyncMock).toHaveBeenCalledTimes(2));
    expect(toastMock.success).not.toHaveBeenCalled();
  });

  it('claims success only when every update resolved', async () => {
    render(<Bills />);
    await selectAllAndPay();

    await waitFor(() => expect(toastMock.success).toHaveBeenCalledTimes(1));
    expect(toastMock.error).not.toHaveBeenCalled();
  });

  it('hides New Bill and row payment checkboxes for a viewer without finance:bills:manage', () => {
    const viewerAccess = createEffectiveAccess('finance', {
      permissions: ['finance:bills:view'],
    });
    useUserStoreMock.mockImplementation(
      (selector: (state: { user: { effectiveAccess: unknown } }) => unknown) =>
        selector({ user: { effectiveAccess: viewerAccess } })
    );

    render(<Bills />);

    expect(screen.queryByRole('button', { name: 'financeBills.new' })).not.toBeInTheDocument();
    expect(screen.queryAllByRole('checkbox')).toHaveLength(0);
    expect(useErpReceivedPurchaseOrdersMock).toHaveBeenCalledWith({ enabled: false });
  });

  it('skips ERP purchase-order query when caller lacks erp:purchasing:view', () => {
    render(<Bills />);

    expect(screen.getByRole('button', { name: 'financeBills.new' })).toBeInTheDocument();
    expect(useErpReceivedPurchaseOrdersMock).toHaveBeenCalledWith({ enabled: false });
  });
});

describe('New bill without the business settings', () => {
  it('keeps Create off so no bill is saved in a default currency', () => {
    render(
      <FinanceSettingsReadyContext.Provider value={false}>
        <Bills />
      </FinanceSettingsReadyContext.Provider>
    );
    fireEvent.click(screen.getByRole('button', { name: 'financeBills.new' }));

    expect(screen.getByRole('button', { name: /financeBills\.create/ })).toBeDisabled();
  });
});
