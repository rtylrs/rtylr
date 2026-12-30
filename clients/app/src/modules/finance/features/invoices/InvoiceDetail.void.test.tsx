import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { toast } from 'sonner';
import { initTestI18n } from '../../shared/testing/i18n';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import InvoiceDetail from './InvoiceDetail';

const client = vi.hoisted(() => ({ getInvoice: vi.fn(), updateInvoiceStatus: vi.fn() }));

vi.mock('../../../../shared/stores/userStore', () => {
  const effectiveAccess = createEffectiveAccess('finance', { isOwner: true });
  const state = { user: { effectiveAccess }, effectiveAccess };
  return {
    useUserStore: Object.assign((selector: (value: typeof state) => unknown) => selector(state), {
      getState: () => state,
      subscribe: () => () => undefined,
    }),
  };
});
vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => client,
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({
  getRouteApi: () => ({ useParams: () => ({ id: '7' }) }),
  useNavigate: () => vi.fn(),
}));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock('../../shared/hooks/queries/useWorkProjects', () => ({
  useWorkProjects: () => ({ data: null }),
}));
vi.mock('../../shared/components/PageHeader', () => ({
  default: ({ actions }: { actions?: React.ReactNode }) => <div>{actions}</div>,
}));
vi.mock('../../shared/components/InvoicePreview', () => ({ default: () => null }));

const answer = (status: string, amountPaid: number): void => {
  client.getInvoice.mockResolvedValue({
    invoice: {
      id: '7',
      invoiceNumber: 'INV-7',
      clientName: 'Client 7',
      clientEmail: 'client7@example.test',
      status,
      issueDate: '2026-08-01',
      dueDate: '2026-08-31',
      currency: 'USD',
      total: 10,
      amountPaid,
      items: [],
    },
    payments: [],
  });
};

const open = async (status: string, amountPaid: number): Promise<void> => {
  answer(status, amountPaid);
  render(
    <QueryClientProvider client={new QueryClient()}>
      <InvoiceDetail />
    </QueryClientProvider>
  );
  await screen.findByRole('button', { name: 'Clone' });
};

describe('voiding from the page of an invoice', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    await initTestI18n('en');
  });

  it.each([
    ['draft', 0, 1],
    ['sent', 0, 1],
    ['overdue', 0, 1],
    ['partial', 4, 0],
    ['overdue', 4, 0],
    ['paid', 10, 0],
    ['cancelled', 0, 0],
  ])('is offered on %s with %i paid: %i', async (status, paid, count) => {
    await open(status, paid);
    expect(screen.queryAllByRole('button', { name: 'Void' })).toHaveLength(count);
  });

  it.each([
    ['sent', '10'],
    ['cancelled', '0'],
    ['void', '0'],
  ])('shows on %s a balance due of %s', async (status, amount) => {
    await open(status, 0);
    const row = screen.getByText('Balance due').parentElement;
    expect(row?.textContent?.replace(/[^0-9.]/g, '').replace(/\.0+$/, '')).toBe(amount);
  });

  it('says once why the server refused', async () => {
    const message = 'This invoice has a payment and cannot be voided.';
    client.updateInvoiceStatus.mockRejectedValue(
      Object.assign(new Error('Conflict'), { body: JSON.stringify({ message }) })
    );
    await open('sent', 0);
    fireEvent.click(screen.getByRole('button', { name: 'Void' }));
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Void' }));
    await waitFor(() => expect(toast.error).toHaveBeenCalled());
    await waitFor(() =>
      expect(
        within(screen.getByRole('dialog')).getByRole('button', { name: 'Void' })
      ).not.toBeDisabled()
    );
    expect(vi.mocked(toast.error).mock.calls).toEqual([[message]]);
    expect(toast.success).not.toHaveBeenCalled();
  });

  it('shows the payment that made the server refuse', async () => {
    client.updateInvoiceStatus.mockRejectedValue(new Error('Conflict'));
    await open('sent', 0);
    fireEvent.click(screen.getByRole('button', { name: 'Void' }));
    answer('partial', 4);
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Void' }));
    await waitFor(() =>
      expect(screen.getByText('Balance due').parentElement).toHaveTextContent('6')
    );
  });
});
