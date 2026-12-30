import React from 'react';
import { render, screen, fireEvent, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Invoices from './Invoices';

const invoice = {
  id: 'INV-100',
  client: 'Acme Corp',
  amount: 1250,
  currency: 'USD',
  paid: 0,
  status: 'Sent' as const,
  dueDate: '2026-08-31',
  issuedDate: '2026-08-01',
};

const { navigateMock, useInvoicesMock } = vi.hoisted(() => ({
  navigateMock: vi.fn(),
  useInvoicesMock: vi.fn(),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children?: React.ReactNode }) => <a href="#">{children}</a>,
  useNavigate: () => navigateMock,
}));

vi.mock('motion/react', () => ({
  motion: {
    div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div>,
  },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));

vi.mock('./useInvoices', () => ({
  useInvoices: useInvoicesMock,
  useUpdateInvoiceStatus: () => ({ mutate: vi.fn(), isPending: false }),
  useCreateInvoice: () => ({ mutate: vi.fn(), isPending: false }),
  useReadInvoices: () => ({ mutate: vi.fn(), isPending: false }),
}));

vi.mock('../../shared/hooks/queries/useUnbilledBillableEntries', () => ({
  useUnbilledBillableEntries: vi.fn(() => ({ data: null })),
  useMarkEntriesInvoiced: vi.fn(() => ({ mutate: vi.fn(), isPending: false })),
}));

vi.mock('../../shared/components/PageHeader', () => ({
  default: ({ actions, subtitle }: { actions?: React.ReactNode; subtitle?: React.ReactNode }) => (
    <div>
      <p data-testid="subtitle">{subtitle}</p>
      {actions}
    </div>
  ),
}));

vi.mock('../../shared/components/MoneyDisplay', () => ({
  default: ({ amount, currency }: { amount: number; currency?: string }) => (
    <span data-currency={currency}>{amount}</span>
  ),
}));

vi.mock('../../shared/components/Skeleton', () => ({ SkeletonRow: () => null }));
vi.mock('../../shared/components/InvoiceStatusFilter', () => ({
  default: () => null,
}));
vi.mock('../../shared/components/DownloadPdfButton', () => ({
  default: () => <button type="button">PDF</button>,
}));
vi.mock('../../shared/components/SendInvoiceModal', () => ({ default: () => null }));
vi.mock('../../shared/lib/exports', () => ({
  exportQuickbooksInvoices: vi.fn(),
  exportXeroInvoices: vi.fn(),
}));

describe('Invoices table layout', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useInvoicesMock.mockReturnValue({
      data: { invoices: [invoice], hasMore: false },
      isLoading: false,
    });
  });

  it('shows each invoice in the currency it was issued in', () => {
    useInvoicesMock.mockReturnValue({
      data: { invoices: [{ ...invoice, amount: 1.235, currency: 'KWD' }], hasMore: false },
      isLoading: false,
    });
    render(<Invoices />);

    expect(within(screen.getByRole('table')).getByText('1.235')).toHaveAttribute(
      'data-currency',
      'KWD'
    );
  });

  it('names the status with the shared translated badge', () => {
    render(<Invoices />);

    expect(screen.getByText('financeInvoices.status.sent')).toBeInTheDocument();
    expect(screen.queryByText('Sent')).not.toBeInTheDocument();
  });

  it('keeps the wide table horizontally scrollable for RTL layouts', () => {
    render(<Invoices />);

    const table = screen.getByRole('table');
    const scrollContainer = table.parentElement;

    expect(scrollContainer).not.toBeNull();
    expect(scrollContainer).toHaveStyle({ overflowX: 'auto' });
    expect(table).toHaveStyle({ minWidth: '720px' });
  });
});

describe('Invoices payment', () => {
  it('is offered on open invoices only', () => {
    const statuses = ['Draft', 'Sent', 'Overdue', 'Paid', 'Cancelled'];
    useInvoicesMock.mockReturnValue({
      data: {
        invoices: statuses.map((status) => ({ ...invoice, id: status, status })),
        hasMore: false,
      },
      isLoading: false,
    });
    render(<Invoices />);

    const offered = screen.getAllByRole('button', { name: /^Mark invoice .* paid$/ });
    expect(offered.map((button) => button.getAttribute('aria-label'))).toEqual([
      'Mark invoice Sent paid',
      'Mark invoice Overdue paid',
    ]);
  });
});

describe('Invoices total', () => {
  it('leaves cancelled invoices out', () => {
    useInvoicesMock.mockReturnValue({
      data: {
        invoices: [
          invoice,
          { ...invoice, id: 'INV-101', amount: 40, status: 'Paid' },
          { ...invoice, id: 'INV-102', amount: 3000, status: 'Cancelled' },
        ],
        hasMore: false,
      },
      isLoading: false,
    });
    render(<Invoices />);

    expect(screen.getByTestId('subtitle')).toHaveTextContent('3 invoices · 1290 total');
  });
});

describe('Invoices empty state', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useInvoicesMock.mockReturnValue({
      data: { invoices: [], hasMore: false },
      isLoading: false,
    });
  });

  it('renders the shared EmptyState CTA and navigates to the new invoice screen on click', () => {
    render(<Invoices />);

    expect(screen.queryByRole('table')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'financeInvoices.emptyCta' }));

    expect(navigateMock).toHaveBeenCalledWith({ to: '/finance/invoices/new' });
  });
});
