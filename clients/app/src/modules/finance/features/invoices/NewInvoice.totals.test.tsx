import React from 'react';
import { render, screen, fireEvent, within } from '@testing-library/react';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import NewInvoice from './NewInvoice';
import { initTestI18n } from '../../shared/testing/i18n';

interface Callbacks {
  onSuccess?: (value: unknown) => void;
}

const mocks = vi.hoisted(() => ({
  createInvoiceMock: vi.fn(),
  updateStatusMock: vi.fn(),
  listCrmCustomersMock: vi.fn(),
  toastSuccess: vi.fn(),
}));

vi.mock('../../shared/lib/clients', () => ({
  listCrmCustomers: mocks.listCrmCustomersMock,
}));

vi.mock('@tanstack/react-router', () => ({
  getRouteApi: () => ({ useSearch: () => ({ clone: undefined, client: '42' }) }),
  useNavigate: () => vi.fn(),
}));

vi.mock('@voxire/api', () => ({
  unwrap: (value: unknown) => Promise.resolve(value),
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

vi.mock('motion/react', () => ({
  motion: { div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div> },
}));

vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: mocks.toastSuccess } }));

vi.mock('./useInvoices', () => ({
  useCreateInvoice: () => ({ mutate: mocks.createInvoiceMock, isPending: false }),
  useUpdateInvoiceStatus: () => ({ mutate: mocks.updateStatusMock, isPending: false }),
  useInvoiceDetail: () => ({ data: undefined, isLoading: false }),
}));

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
  mocks.createInvoiceMock.mockReset();
  mocks.updateStatusMock.mockReset();
  mocks.toastSuccess.mockReset();
  mocks.listCrmCustomersMock.mockReset();
  mocks.listCrmCustomersMock.mockResolvedValue({
    customers: [{ id: 42, name: 'Acme Corp', email: 'billing@acme.test' }],
  });
});

const next = () => fireEvent.click(screen.getByRole('button', { name: /Next/ }));

// Each row is description, quantity, price and tax rate; rows after the first
// come from "Add line item" with the default tax rate.
const fillLines = (
  lines: { description: string; quantity: number; price: string; tax: number }[]
) => {
  lines
    .slice(1)
    .forEach(() => fireEvent.click(screen.getByRole('button', { name: /Add line item/ })));
  const descriptions = screen.getAllByPlaceholderText('Description');
  const numbers = screen.getAllByRole('spinbutton');
  const texts = screen.getAllByRole('textbox').filter((el) => !descriptions.includes(el));
  lines.forEach((line, i) => {
    fireEvent.change(descriptions[i], { target: { value: line.description } });
    fireEvent.change(numbers[i * 2], { target: { value: String(line.quantity) } });
    fireEvent.change(texts[i], { target: { value: line.price } });
    fireEvent.change(numbers[i * 2 + 1], { target: { value: String(line.tax) } });
  });
};

// The preview's summary rows: the label and its amount share a row.
const previewRow = (label: string) => {
  const row = screen.getByText(label, { selector: 'span' }).parentElement;
  if (!row) throw new Error(`No preview row for ${label}`);
  return row.textContent?.replace(label, '');
};

const fillToTaxStep = async (
  lines: Parameters<typeof fillLines>[0],
  discount: number
): Promise<void> => {
  render(<NewInvoice />);
  await screen.findByText('Acme Corp');
  next();
  fillLines(lines);
  next();
  fireEvent.change(screen.getByRole('spinbutton'), { target: { value: String(discount) } });
};

describe('NewInvoice totals', () => {
  it('charges the line tax once, after the discount, in the breakdown, preview and payload', async () => {
    await fillToTaxStep([{ description: 'Consulting', quantity: 1, price: '100', tax: 8.5 }], 10);
    const breakdownTotal = screen.getByText('Total').parentElement;
    expect(within(breakdownTotal as HTMLElement).getByText('$97.65')).toBeInTheDocument();

    next();
    expect(previewRow('Subtotal')).toBe('$100.00');
    expect(previewRow('Discount')).toBe('-$10.00');
    expect(previewRow('Tax')).toBe('$7.65');
    expect(previewRow('Total')).toBe('$97.65');

    fireEvent.click(screen.getByRole('button', { name: /Save as Draft/ }));
    const payload = mocks.createInvoiceMock.mock.calls[0]?.[0];
    // The rate lives on the line; an invoice rate as well would tax it twice.
    expect(payload).toMatchObject({ taxRate: 0, discountType: 'fixed', discountValue: 10 });
    expect(payload.items).toEqual([expect.objectContaining({ unitPrice: 100, taxRate: 8.5 })]);
  });

  it('shares a fixed discount across several lines the way the server does', async () => {
    await fillToTaxStep(
      [
        { description: 'Espresso beans', quantity: 3, price: '19.99', tax: 11 },
        { description: 'Grinder service', quantity: 1, price: '250', tax: 11 },
        { description: 'Delivery', quantity: 2, price: '12.5', tax: 0 },
      ],
      15
    );
    next();
    expect(previewRow('Subtotal')).toBe('$334.97');
    expect(previewRow('Discount')).toBe('-$15.00');
    expect(previewRow('Tax')).toBe('$32.57');
    expect(previewRow('Total')).toBe('$352.54');
  });

  it('names the saved invoice by the number the server gave it', async () => {
    await fillToTaxStep([{ description: 'Consulting', quantity: 1, price: '100', tax: 8.5 }], 0);
    next();
    expect(screen.getByText('Number assigned when saved')).toBeInTheDocument();
    expect(screen.queryByText(/INV-\d{6}/)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Save as Draft/ }));
    const [, draft] = mocks.createInvoiceMock.mock.calls[0] as [unknown, Callbacks];
    draft.onSuccess?.({ id: '31', number: 'INV-2026-0007' });
    expect(mocks.toastSuccess).toHaveBeenCalledWith('Invoice INV-2026-0007 saved as draft');
  });

  it('names the sent invoice by the number the server gave it', async () => {
    await fillToTaxStep([{ description: 'Consulting', quantity: 1, price: '100', tax: 8.5 }], 0);
    next();
    fireEvent.click(screen.getByRole('button', { name: /Save & Send/ }));
    const [, created] = mocks.createInvoiceMock.mock.calls[0] as [unknown, Callbacks];
    created.onSuccess?.({ id: '32', number: 'INV-2026-0008' });
    const [, marked] = mocks.updateStatusMock.mock.calls[0] as [unknown, Callbacks];
    marked.onSuccess?.(undefined);
    expect(mocks.toastSuccess).toHaveBeenCalledWith('Invoice INV-2026-0008 marked as sent');
  });
});
