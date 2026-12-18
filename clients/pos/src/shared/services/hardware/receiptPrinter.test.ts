import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { printReceipt, type ReceiptData } from './receiptPrinter';

const receipt: ReceiptData = {
  businessName: 'Two Shots',
  orderNumber: '42',
  items: [{ name: 'Flat white', quantity: 1, unitPrice: 4.5, total: 4.5, modifiers: [] }],
  subtotal: 4.5,
  taxAmount: 0,
  discountAmount: 0,
  tipAmount: 0,
  total: 4.5,
  paymentMethod: 'cash',
  amountPaid: 4.5,
  changeDue: 0,
  footerMessage: 'See you soon',
};

const sentReceipt = (): Record<string, unknown> =>
  (vi.mocked(invoke).mock.calls[0][1] as { receipt: Record<string, unknown> }).receipt;

beforeEach(() => {
  vi.mocked(invoke).mockReset().mockResolvedValue('Receipt sent');
});

describe('printReceipt payload', () => {
  it('sends the Rennili URL and the full order number as their own fields', async () => {
    await printReceipt(
      { type: 'network', host: '10.0.0.5' },
      {
        ...receipt,
        fullOrderNumber: 'ORD-20261201-0042',
        renniliUrl: 'https://rennili.rtylr.com/t/tok',
      },
    );

    expect(invoke).toHaveBeenCalledWith('print_receipt', expect.anything());
    expect(sentReceipt()).toMatchObject({
      order_number: '42',
      full_order_number: 'ORD-20261201-0042',
      footer_message: 'See you soon',
      rennili_url: 'https://rennili.rtylr.com/t/tok',
    });
  });

  it('sends the order note and the delivery address as their own fields', async () => {
    await printReceipt(
      { type: 'network', host: '10.0.0.5' },
      { ...receipt, orderNote: 'Ring twice', deliveryAddress: '12 Hamra Street' },
    );

    expect(sentReceipt()).toMatchObject({
      order_note: 'Ring twice',
      delivery_address: '12 Hamra Street',
    });
  });

  it('sends the payment status, and paid when the receipt names none', async () => {
    await printReceipt({ type: 'network', host: '10.0.0.5' }, receipt);
    expect(sentReceipt()).toMatchObject({ payment_status: 'paid' });

    vi.mocked(invoke).mockClear();
    await printReceipt(
      { type: 'network', host: '10.0.0.5' },
      { ...receipt, paymentMethod: '', amountPaid: 0, paymentStatus: 'unpaid' },
    );
    expect(sentReceipt()).toMatchObject({ payment_status: 'unpaid', amount_paid: 0 });
  });

  it('sends nulls when the order has no ticket, which the native side reads as no QR', async () => {
    await printReceipt({ type: 'windows', printerName: 'Default' }, receipt);

    expect(sentReceipt()).toMatchObject({ full_order_number: null, rennili_url: null });
  });
});
