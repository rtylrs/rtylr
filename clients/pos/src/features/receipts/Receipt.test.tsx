import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Receipt as ReceiptRecord } from '../../shared/types/pos';
import { switchLanguage } from '../../test/i18n';

const openOrderTicket = vi.hoisted(() => vi.fn());
const printReceipt = vi.hoisted(() => vi.fn());
const store = vi.hoisted(() => ({ receipts: [] as ReceiptRecord[] }));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({ openOrderTicket }),
}));
vi.mock('react-router-dom', () => ({ useNavigate: () => vi.fn() }));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));
vi.mock('qrcode', () => ({ default: { toCanvas: vi.fn(() => Promise.resolve()) } }));
vi.mock('../../layouts/POSLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('motion/react', () => ({
  motion: new Proxy(
    {},
    {
      get: (_t, tag: string) =>
        ({ children, initial: _i, animate: _a, transition: _tr, ...rest }: Record<string, unknown>) =>
          React.createElement(tag, rest, children as React.ReactNode),
    },
  ),
}));
vi.mock('../../shared/services/hardware/receiptPrinter', () => ({ printReceipt }));
vi.mock('../../shared/stores/receiptsStore', () => ({
  useReceiptsStore: (selector: (s: typeof store) => unknown) => selector(store),
}));
vi.mock('../../shared/stores/settingsStore', () => ({
  useSettingsStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({
      printer: { transport: 'windows', name: 'Default', drawerPin: 2 },
      business: { name: 'Two Shots', address: '', phone: '' },
      receiptFooter: 'See you soon',
    }),
}));

import Receipt from './Receipt';

const receipt = (overrides: Partial<ReceiptRecord> = {}): ReceiptRecord => ({
  id: 'receipt-local-1',
  orderId: 'local-1',
  orderNumber: 'ORD-20261201-0042',
  total: 4.5,
  printedAt: '2026-12-01T09:00:00.000Z',
  items: [{ name: 'Flat white', qty: 1, price: 4.5 }],
  payments: [{ id: 'p1', method: 'cash', amount: 4.5, createdAt: '2026-12-01T09:00:00.000Z' }],
  ...overrides,
});

beforeEach(() => {
  openOrderTicket.mockReset();
  printReceipt.mockReset().mockResolvedValue({ status: 'printed', message: 'ok' });
});

afterEach(() => cleanup());

describe('order placed screen', () => {
  it('shows and prints the short number the board and phone use', async () => {
    store.receipts = [receipt()];
    render(<Receipt />);

    expect(screen.getByText('#42')).toBeTruthy();
    expect(screen.getByText(/ORD-20261201-0042/, { selector: 'p' })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /Print/ }));

    await waitFor(() => expect(printReceipt).toHaveBeenCalledTimes(1));
    expect(printReceipt.mock.calls[0][1]).toMatchObject({
      orderNumber: '42',
      fullOrderNumber: 'ORD-20261201-0042',
      renniliUrl: undefined,
    });
  });

  it('shows and prints what the customer wrote', async () => {
    const { useReceiptsStore } = await vi.importActual<
      typeof import('../../shared/stores/receiptsStore')
    >('../../shared/stores/receiptsStore');
    useReceiptsStore.getState().add(
      receipt({
        items: [{ name: 'Flat white', qty: 1, price: 4.5, note: 'no sugar' }],
        note: 'Ring twice',
        deliveryAddress: '12 Hamra Street',
      }),
    );
    store.receipts = useReceiptsStore.getState().receipts;
    render(<Receipt />);

    for (const words of ['no sugar', 'Ring twice', '12 Hamra Street']) {
      expect(screen.getByText(words)).toBeTruthy();
    }

    fireEvent.click(screen.getByRole('button', { name: /Print/ }));
    await waitFor(() => expect(printReceipt).toHaveBeenCalledTimes(1));
    expect(printReceipt.mock.calls[0][1]).toMatchObject({
      items: [{ notes: 'no sugar' }],
      orderNote: 'Ring twice',
      deliveryAddress: '12 Hamra Street',
    });
  });

  it('prints no payment for a receipt that has none', async () => {
    store.receipts = [receipt({ payments: [], paymentStatus: 'unpaid' })];
    render(<Receipt />);

    expect(screen.getByText('NOT PAID')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /Print/ }));
    await waitFor(() => expect(printReceipt).toHaveBeenCalledTimes(1));
    expect(printReceipt.mock.calls[0][1]).toMatchObject({
      paymentMethod: '',
      amountPaid: 0,
      paymentStatus: 'unpaid',
    });
  });

  it('shows the Rennili QR for a counter order and prints it apart from the venue footer', async () => {
    openOrderTicket.mockResolvedValue({ publicToken: 'tok-counter' });
    store.receipts = [receipt({ counterTicketOrderId: '301' })];
    render(<Receipt />);

    await screen.findByText('Scan to get a ring when your order is ready');
    expect(openOrderTicket).toHaveBeenCalledWith({ orderId: '301' });
    const paper = screen.getByTestId('receipt-rennili-qr');
    expect(paper.textContent).toContain('Scan for a ring when your order is ready');
    expect(paper.textContent).toContain('rennili.rtylr.com/t/tok-counter');

    fireEvent.click(screen.getByRole('button', { name: /Print/ }));
    await waitFor(() => expect(printReceipt).toHaveBeenCalledTimes(1));
    expect(printReceipt.mock.calls[0][1]).toMatchObject({
      footerMessage: 'See you soon',
      renniliUrl: 'https://rennili.rtylr.com/t/tok-counter',
    });
  });

  it('shows no QR, and asks for no ticket, for an order that is not a counter order', async () => {
    store.receipts = [receipt()];
    render(<Receipt />);

    await Promise.resolve();
    expect(screen.queryByTestId('counter-ticket-qr')).toBeNull();
    expect(screen.queryByTestId('receipt-rennili-qr')).toBeNull();
    expect(openOrderTicket).not.toHaveBeenCalled();
  });

  it('shows nothing when the venue has counter order QRs off', async () => {
    openOrderTicket.mockRejectedValue(Object.assign(new Error('off'), { statusCode: 409 }));
    store.receipts = [receipt({ counterTicketOrderId: '302' })];
    render(<Receipt />);

    await waitFor(() => expect(openOrderTicket).toHaveBeenCalledTimes(1));
    await Promise.resolve();
    expect(screen.queryByTestId('counter-ticket-qr')).toBeNull();
  });

  it('translates the screen around the receipt but keeps the receipt itself English', async () => {
    await switchLanguage('ar');
    store.receipts = [receipt()];
    render(<Receipt />);

    expect(screen.getByRole('heading', { name: 'تم تسجيل الطلب' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'طباعة' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'طلب جديد' })).toBeTruthy();
    // ReceiptPreview mirrors the printer, which prints English.
    expect(screen.getByText('Total')).toBeTruthy();
  });
});
