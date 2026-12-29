import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { i18next } from '@voxire/i18n';
import NewInvoice from './invoices/NewInvoice';
import NewExpense from './expenses/NewExpense';
import Bills from './bills/Bills';
import Quotes from './quotes/Quotes';
import RecordPaymentModal from '../shared/components/RecordPaymentModal';
import { initTestI18n } from '../shared/testing/i18n';

/** Every form that takes money through CurrencyInput, and the amount each one sends. */
const mocks = vi.hoisted(() => ({
  invoice: vi.fn(),
  expense: vi.fn(),
  bill: vi.fn(),
  quote: vi.fn(),
  payment: vi.fn(),
}));

const idle = vi.hoisted(() => () => ({ mutate: vi.fn(), mutateAsync: vi.fn(), isPending: false }));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock('@tanstack/react-router', () => ({
  getRouteApi: () => ({ useSearch: () => ({ clone: undefined, client: '42' }) }),
  useNavigate: () => vi.fn(),
  Link: ({ children }: { children?: React.ReactNode }) => <span>{children}</span>,
}));
vi.mock('../shared/lib/clients', () => ({
  listCrmCustomers: () =>
    Promise.resolve({ customers: [{ id: 42, name: 'Acme Corp', email: 'billing@acme.test' }] }),
}));
vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  unwrap: (value: unknown) => Promise.resolve(value),
}));
vi.mock('../shared/lib/financePermissions', () => ({ canFinancePermission: () => true }));
vi.mock('../shared/hooks/queries/useSignedContracts', () => ({
  useSignedContracts: () => ({ data: null }),
}));
vi.mock('../shared/hooks/queries/useWorkProjects', () => ({
  useWorkProjects: () => ({ data: null }),
}));
vi.mock('../shared/hooks/useExpenseCategories', () => ({
  useExpenseCategories: () => ({ data: [{ id: 11, name: 'Supplies', color: '' }] }),
}));
vi.mock('../shared/hooks/queries/useErpSuppliers', () => ({
  useErpSuppliers: () => ({ data: [], isLoading: false }),
}));
vi.mock('../../../shared/hooks/queries/useBusinesses', () => ({
  useBusinessTimezone: () => ({ data: 'UTC', isLoading: false }),
}));
vi.mock('../shared/hooks/queries/useErpReceivedPurchaseOrders', () => ({
  useErpReceivedPurchaseOrders: () => ({ data: [] }),
}));
vi.mock('../shared/components/PageHeader', () => ({
  default: ({ actions }: { actions?: React.ReactNode }) => <div>{actions}</div>,
}));
vi.mock('../shared/components/ReceiptUpload', () => ({ default: () => null }));
vi.mock('./invoices/useInvoices', () => ({
  useCreateInvoice: () => ({ mutate: mocks.invoice, isPending: false }),
  useUpdateInvoiceStatus: idle,
  useInvoiceDetail: () => ({ data: undefined }),
  useRecordPayment: () => ({ mutate: mocks.payment, isPending: false }),
}));
vi.mock('./expenses/useExpenses', () => ({
  useCreateExpense: () => ({ mutate: mocks.expense, isPending: false }),
}));
vi.mock('./bills/useBills', () => ({
  BILLS_PAGE_SIZE: 50,
  useBills: () => ({ data: [], isLoading: false }),
}));
vi.mock('../shared/hooks/queries/useBills', () => ({
  useCreateBill: () => ({ mutate: mocks.bill, isPending: false }),
  useUpdateBill: idle,
}));
vi.mock('./quotes/useQuotes', () => ({
  useQuotes: () => ({ data: { quotes: [], hasMore: false }, isLoading: false }),
  useCreateQuote: () => ({ mutate: mocks.quote, isPending: false }),
  useConvertQuote: idle,
  useUpdateQuoteStatus: idle,
}));

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  vi.clearAllMocks();
});

const press = (name: RegExp) =>
  fireEvent.click(screen.getAllByRole('button', { name }).slice(-1)[0]);

const amountField = () => {
  const field = document.querySelector<HTMLInputElement>('input[inputmode="decimal"]');
  if (!field) throw new Error('No amount field');
  return field;
};

const enter = async (field: HTMLElement, text: string) => {
  const user = userEvent.setup();
  await user.clear(field);
  if (text) await user.type(field, text);
};

type Form = [name: string, submit: (text: string) => Promise<void>, sent: () => unknown[]];

const amountsOf = (mutate: ReturnType<typeof vi.fn>) => () =>
  mutate.mock.calls.map(([body]) => body.amount);

const FORMS: Form[] = [
  [
    'New invoice',
    async (text) => {
      render(<NewInvoice />);
      await screen.findByText('Acme Corp');
      press(/Next/);
      await enter(screen.getByLabelText('Description'), 'Catering');
      await enter(screen.getByLabelText('Price'), text);
      press(/Next/);
      if (!text) return;
      press(/Next/);
      press(/Save as Draft/);
    },
    () => mocks.invoice.mock.calls.map(([body]) => body.items[0].unitPrice),
  ],
  [
    'New expense',
    async (text) => {
      render(<NewExpense />);
      await enter(screen.getByPlaceholderText('Client dinner, Uber ride...'), 'Eggs');
      fireEvent.change(screen.getByRole('combobox', { name: 'Category' }), {
        target: { value: '11' },
      });
      await enter(amountField(), text);
      press(/Submit/);
    },
    amountsOf(mocks.expense),
  ],
  [
    'New bill',
    async (text) => {
      render(<Bills />);
      press(/New Bill/);
      const dialog = screen.getByRole('dialog');
      await enter(dialog.querySelectorAll('input')[0], 'Fresh Farms');
      await enter(amountField(), text);
      press(/Create Bill/);
    },
    amountsOf(mocks.bill),
  ],
  [
    'New quote',
    async (text) => {
      render(<Quotes />);
      press(/New Quote/);
      const dialog = screen.getByRole('dialog');
      await enter(dialog.querySelectorAll('input')[0], 'Acme Corp');
      await enter(amountField(), text);
      press(/Create Quote/);
    },
    amountsOf(mocks.quote),
  ],
  [
    'Record payment',
    async (text) => {
      render(
        <RecordPaymentModal open onClose={vi.fn()} invoiceId="1" amount={2000000} currency="USD" />
      );
      await enter(screen.getByPlaceholderText('Transaction ID or receipt number'), 'TXN-1');
      await enter(amountField(), text);
      press(/Record Payment/);
    },
    amountsOf(mocks.payment),
  ],
];

describe.each(FORMS)('%s', (_name, submit, sent) => {
  it.each([
    ['٢٥٫٥٠', 25.5],
    ['25.50', 25.5],
    ['1,234.50', 1234.5],
    ['1,500,000', 1500000],
    ['1.234.567,89', 1234567.89],
  ])('sends %s as %d', async (text, amount) => {
    await submit(text);
    expect(sent()).toEqual([amount]);
  });

  it('sends nothing for an empty amount', async () => {
    await submit('');
    expect(sent()).toEqual([]);
  });
});

describe('New invoice with a quantity left empty', () => {
  const clearQuantity = async () => {
    render(<NewInvoice />);
    await screen.findByText('Acme Corp');
    press(/Next/);
    await enter(screen.getByLabelText('Description'), 'Catering');
    await enter(screen.getByLabelText('Price'), '10');
    await enter(screen.getByLabelText('Qty'), '12');
    fireEvent.blur(screen.getByLabelText('Qty'));
    await enter(screen.getByLabelText('Qty'), '');
    expect(screen.getByLabelText('Qty')).toHaveValue('');
  };
  const quantities = () => mocks.invoice.mock.calls.map(([body]) => body.items[0].quantity);

  // A tap on an iPhone does not always take the focus out of the field first.
  it.each([
    ['Next', () => [/Next/, /Next/].forEach(press)],
    ['the Preview step', () => press(/Preview/)],
  ])(
    'shows and sends the number the field had when %s is pressed without leaving it',
    async (_way, go) => {
      await clearQuantity();
      go();
      expect(screen.getAllByText('$120.00').length).toBeGreaterThan(0);
      expect(screen.getByText('12', { exact: true })).toBeInTheDocument();
      press(/Save as Draft/);
      expect(quantities()).toEqual([12]);
    }
  );
});

describe('Record payment for an amount with three decimals', () => {
  afterEach(async () => {
    await i18next.changeLanguage('en');
  });

  it('sends the prefilled amount after it is typed over in French', async () => {
    await i18next.changeLanguage('fr');
    render(
      <RecordPaymentModal open onClose={vi.fn()} invoiceId="1" amount={12.345} currency="TND" />
    );
    expect(amountField()).toHaveValue('12,345');
    await userEvent.setup().type(amountField(), '{Backspace}4');
    fireEvent.change(screen.getAllByRole('textbox')[1], { target: { value: 'TXN-1' } });
    press(/Record Payment/);
    expect(amountsOf(mocks.payment)()).toEqual([12.344]);
  });
});

describe('the room for the currency symbol', () => {
  it.each([
    ['USD', 28],
    ['KWD', 51],
    ['LBP', 51],
    ['CHF', 51],
  ])('starts a %s amount after the symbol', (currency, room) => {
    render(
      <RecordPaymentModal open onClose={vi.fn()} invoiceId="1" amount={2000} currency={currency} />
    );
    expect(amountField().style.paddingInlineStart).toBe(`${room}px`);
  });
});
