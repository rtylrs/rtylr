// @vitest-environment happy-dom
import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import RecordPaymentModal from './RecordPaymentModal';
import { initTestI18n } from '../testing/i18n';

const mocks = vi.hoisted(() => ({
  mutate: vi.fn(),
  toastError: vi.fn(),
  toastSuccess: vi.fn(),
}));

vi.mock('../../features/invoices/useInvoices', () => ({
  useRecordPayment: () => ({ mutate: mocks.mutate, isPending: false }),
}));

vi.mock('sonner', () => ({
  toast: { error: mocks.toastError, success: mocks.toastSuccess },
}));

vi.mock('@voxire/api', () => ({
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
}));

vi.mock('./Modal', () => ({
  default: ({ children, footer }: { children?: React.ReactNode; footer?: React.ReactNode }) => (
    <div>
      {children}
      {footer}
    </div>
  ),
}));

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  vi.clearAllMocks();
  mocks.mutate.mockReset();
});

describe('RecordPaymentModal', () => {
  it('converts the displayed major-unit amount back to the API major-unit amount', () => {
    render(
      <RecordPaymentModal open onClose={vi.fn()} invoiceId="INV-1" amount={500} currency="USD" />
    );

    const amountInput = screen.getByDisplayValue('500');
    fireEvent.change(amountInput, { target: { value: '250' } });
    fireEvent.change(screen.getByPlaceholderText('Transaction ID or receipt number'), {
      target: { value: 'TXN-1' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Record Payment/ }));

    expect(mocks.mutate).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'INV-1', amount: 250, currency: 'USD' }),
      expect.any(Object)
    );
  });

  it('pays a KWD balance to the fils, not rounded to two decimals', () => {
    render(
      <RecordPaymentModal open onClose={vi.fn()} invoiceId="INV-1" amount={1.235} currency="KWD" />
    );

    expect(screen.getByDisplayValue('1.235')).toBeInTheDocument();
    fireEvent.change(screen.getByPlaceholderText('Transaction ID or receipt number'), {
      target: { value: 'TXN-1' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Record Payment/ }));

    expect(mocks.toastError).not.toHaveBeenCalled();
    expect(mocks.mutate).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'INV-1', amount: 1.235, currency: 'KWD' }),
      expect.any(Object)
    );
  });

  // JPY has no decimals, but tax can leave an invoice owing half a yen.
  const openYenBalance = (amount: number) => {
    render(
      <RecordPaymentModal open onClose={vi.fn()} invoiceId="INV-1" amount={amount} currency="JPY" />
    );
    fireEvent.change(screen.getByPlaceholderText('Transaction ID or receipt number'), {
      target: { value: 'TXN-1' },
    });
  };
  const record = () => fireEvent.click(screen.getByRole('button', { name: /Record Payment/ }));

  it.each([115.5, 0.4])('offers and sends the exact JPY balance of %s', (amount) => {
    openYenBalance(amount);

    expect(screen.getByDisplayValue(String(amount))).toBeInTheDocument();
    record();

    expect(mocks.toastError).not.toHaveBeenCalled();
    expect(mocks.mutate).toHaveBeenCalledWith(
      expect.objectContaining({ amount, currency: 'JPY' }),
      expect.any(Object)
    );
  });

  it('sends a typed JPY amount as typed', () => {
    openYenBalance(115.5);

    fireEvent.change(screen.getByDisplayValue('115.5'), { target: { value: '100' } });
    record();

    expect(mocks.mutate).toHaveBeenCalledWith(
      expect.objectContaining({ amount: 100 }),
      expect.any(Object)
    );
  });

  it('rejects a typed JPY amount just above the balance', () => {
    openYenBalance(115.5);

    fireEvent.change(screen.getByDisplayValue('115.5'), { target: { value: '116' } });
    record();

    expect(mocks.toastError).toHaveBeenCalledWith('Payment cannot exceed the remaining amount due');
    expect(mocks.mutate).not.toHaveBeenCalled();
  });

  it('sends a two decimal balance without floating point noise', () => {
    render(
      <RecordPaymentModal
        open
        onClose={vi.fn()}
        invoiceId="INV-1"
        amount={100.1 - 98.95}
        currency="USD"
      />
    );
    fireEvent.change(screen.getByPlaceholderText('Transaction ID or receipt number'), {
      target: { value: 'TXN-1' },
    });
    record();

    expect(mocks.mutate).toHaveBeenCalledWith(
      expect.objectContaining({ amount: 1.15 }),
      expect.any(Object)
    );
  });

  it('rejects a payment larger than the remaining balance', () => {
    render(
      <RecordPaymentModal open onClose={vi.fn()} invoiceId="INV-1" amount={500} currency="USD" />
    );

    fireEvent.change(screen.getByDisplayValue('500'), { target: { value: '600' } });
    fireEvent.change(screen.getByPlaceholderText('Transaction ID or receipt number'), {
      target: { value: 'TXN-1' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Record Payment/ }));

    expect(mocks.toastError).toHaveBeenCalledWith('Payment cannot exceed the remaining amount due');
    expect(mocks.mutate).not.toHaveBeenCalled();
  });

  describe('when the balance changes while the form is open', () => {
    const form = (amount: number, open = true) => (
      <RecordPaymentModal
        open={open}
        onClose={vi.fn()}
        invoiceId="INV-1"
        amount={amount}
        currency="USD"
      />
    );
    const field = () => screen.getAllByRole('textbox')[0];
    const type = (value: string) => fireEvent.change(field(), { target: { value } });
    const typeReference = () =>
      fireEvent.change(screen.getByPlaceholderText('Transaction ID or receipt number'), {
        target: { value: 'TXN-1' },
      });

    it('offers the new balance while the amount is untouched', () => {
      const { rerender } = render(form(500));
      fireEvent.focus(field());
      fireEvent.blur(field());
      rerender(form(400));
      expect(field()).toHaveValue('400');
      rerender(form(450));
      expect(field()).toHaveValue('450');
    });

    it.each([
      ['lower', 400],
      ['higher', 900],
    ])('keeps and records a typed amount when it is %s', (_case, balance) => {
      const { rerender } = render(form(500));
      type('250');
      rerender(form(balance));
      fireEvent.blur(field());
      expect(field()).toHaveValue('250');
      typeReference();
      record();
      expect(mocks.mutate).toHaveBeenCalledWith(
        expect.objectContaining({ amount: 250 }),
        expect.any(Object)
      );
    });

    it('keeps an amount that was typed equal to the old balance', () => {
      const { rerender } = render(form(500));
      type('50');
      type('500');
      rerender(form(900));
      fireEvent.blur(field());
      expect(field()).toHaveValue('500');
    });

    it('says so when the typed amount is now above the balance', () => {
      const { rerender } = render(form(500));
      type('250');
      rerender(form(200));
      fireEvent.blur(field());
      expect(field()).toHaveValue('250');
      typeReference();
      record();
      expect(mocks.toastError).toHaveBeenCalledWith(
        'Payment cannot exceed the remaining amount due'
      );
      expect(mocks.mutate).not.toHaveBeenCalled();
    });

    it('offers the balance again when the form is opened anew', () => {
      const { rerender } = render(form(500));
      type('250');
      fireEvent.blur(field());
      rerender(form(500, false));
      rerender(form(500));
      expect(field()).toHaveValue('500');
    });
  });
});
