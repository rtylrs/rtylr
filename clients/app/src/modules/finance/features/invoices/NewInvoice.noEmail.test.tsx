import React from 'react';
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { toast } from 'sonner';
import NewInvoice from './NewInvoice';
import { initTestI18n } from '../../shared/testing/i18n';

const { createInvoiceMock, updateInvoiceStatusMock, listCrmCustomersMock } = vi.hoisted(() => ({
  createInvoiceMock: vi.fn(),
  updateInvoiceStatusMock: vi.fn(),
  listCrmCustomersMock: vi.fn(),
}));

vi.mock('../../shared/lib/clients', () => ({
  listCrmCustomers: listCrmCustomersMock,
}));

vi.mock('@tanstack/react-router', () => ({
  getRouteApi: () => ({ useSearch: () => ({ clone: undefined, client: '42' }) }),
  useNavigate: () => vi.fn(),
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({
    createInvoice: createInvoiceMock,
    updateInvoiceStatus: updateInvoiceStatusMock,
    listInvoices: vi.fn(),
  }),
  unwrap: (value: unknown) => Promise.resolve(value),
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));

vi.mock('../../shared/hooks/queries/useSignedContracts', () => ({
  useSignedContracts: () => ({ data: null }),
}));

vi.mock('../../shared/hooks/queries/useWorkProjects', () => ({
  useWorkProjects: () => ({ data: null }),
}));

vi.mock('../../shared/components/PageHeader', () => ({ default: () => null }));

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  vi.mocked(toast.success).mockReset();
  createInvoiceMock.mockReset();
  updateInvoiceStatusMock.mockReset();
  listCrmCustomersMock.mockReset();
});

const renderNewInvoice = () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <NewInvoice />
    </QueryClientProvider>
  );
};

const openPreview = async (email: string | undefined) => {
  listCrmCustomersMock.mockResolvedValue({ customers: [{ id: 42, name: 'Acme Corp', email }] });
  createInvoiceMock.mockResolvedValue({
    invoice: { id: '9', invoiceNumber: 'INV-9', clientName: 'Acme Corp', status: 'draft' },
  });
  updateInvoiceStatusMock.mockResolvedValue({});
  renderNewInvoice();
  await screen.findByText('Acme Corp');
  fireEvent.click(screen.getByRole('button', { name: /Items/ }));
};
const fillLine = () => {
  const [description, price] = screen.getAllByRole('textbox');
  fireEvent.change(description, { target: { value: 'Consulting' } });
  fireEvent.change(price, { target: { value: '100' } });
};
const press = (name: string | RegExp) => fireEvent.click(screen.getByRole('button', { name }));

describe('Save & Send for a client without an email address', () => {
  it.each([undefined, '', '   '])('asks first when the email is %j', async (email) => {
    await openPreview(email);
    fillLine();
    press(/Preview/);
    press('Save & Send');
    const dialog = within(screen.getByRole('dialog', { name: 'No email address' }));
    expect(dialog.getByText(/^This client has no email address/)).toBeInTheDocument();
    await waitFor(() => expect(dialog.getByRole('button', { name: 'Cancel' })).toHaveFocus());
    fireEvent.click(dialog.getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(createInvoiceMock).not.toHaveBeenCalled();

    press('Save & Send');
    press('Mark as sent');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    await waitFor(() => expect(toast.success).toHaveBeenCalledWith('Invoice INV-9 marked as sent'));
    expect(createInvoiceMock).toHaveBeenCalledTimes(1);
    expect(createInvoiceMock.mock.calls[0][0].clientEmail).toBe('');
    expect(updateInvoiceStatusMock).toHaveBeenCalledTimes(1);
  });

  it('points at an unfinished line instead of asking', async () => {
    await openPreview('');
    press(/Preview/);
    press('Save & Send');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(screen.getByRole('alert')).toBeInTheDocument();
  });

  it('does not ask when the invoice is saved as a draft', async () => {
    await openPreview('');
    fillLine();
    press(/Preview/);
    press('Save as Draft');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    await waitFor(() => expect(createInvoiceMock).toHaveBeenCalledTimes(1));
  });

  it('does not ask when there is an email address', async () => {
    await openPreview('billing@acme.test');
    fillLine();
    press(/Preview/);
    press('Save & Send');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    await waitFor(() => expect(updateInvoiceStatusMock).toHaveBeenCalledTimes(1));
    expect(createInvoiceMock.mock.calls[0][0].clientEmail).toBe('billing@acme.test');
  });
});
