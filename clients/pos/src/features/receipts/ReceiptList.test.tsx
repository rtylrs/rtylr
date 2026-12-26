import React from 'react';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useReceiptsStore } from '../../shared/stores/receiptsStore';
import { useUserStore } from '../../shared/stores/userStore';

const getOrderDetail = vi.hoisted(() => vi.fn());
const listReceipts = vi.hoisted(() => vi.fn());

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ getOrderDetail, listReceipts }),
}));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

import ReceiptList from './ReceiptList';

beforeEach(() => {
  useReceiptsStore.getState().clear();
  getOrderDetail.mockReset();
  listReceipts.mockReset().mockResolvedValue({ receipts: [] });
});

afterEach(() => cleanup());

it('keeps the remote summary notes when detail is unavailable', async () => {
  listReceipts.mockResolvedValue({
    receipts: [{
      id: '46', orderNumber: 'ORD-46', note: 'Ring twice', deliveryAddress: '12 Hamra Street',
      items: [{ name: 'Burger', qty: 1, price: 10, note: 'no onion' }],
    }],
  });
  getOrderDetail.mockRejectedValue(new Error('offline'));
  render(<ReceiptList />);
  fireEvent.click(await screen.findByText(/ORD-46/));
  expect(getOrderDetail).toHaveBeenCalledWith({ orderId: '46' });
  for (const words of ['no onion', 'Ring twice', '12 Hamra Street']) {
    expect(await screen.findByText(words)).toBeTruthy();
  }
});

it('adds detail to a populated summary without dropping its notes', async () => {
  listReceipts.mockResolvedValue({
    receipts: [{
      id: '47', orderNumber: 'ORD-47', note: 'Ring twice',
      items: [{ name: 'Burger', qty: 1, price: 10, note: 'no onion' }],
    }],
  });
  getOrderDetail.mockResolvedValue({ order: {
    id: '47', notes: 'Delivery address: 12 Hamra Street\nDisplay currency: USD',
    items: [{ name: 'Burger', quantity: 1, unitPrice: 10 }],
  } });
  render(<ReceiptList />);
  fireEvent.click(await screen.findByText(/ORD-47/));
  expect(await screen.findByText('12 Hamra Street')).toBeTruthy();
  expect(screen.getByText('Ring twice')).toBeTruthy();
  expect(screen.getByText('no onion')).toBeTruthy();
});

it('shows what the customer wrote on a receipt from the server', async () => {
  listReceipts.mockResolvedValue({
    receipts: [{ id: '42', orderNumber: 'ORD-42', total: 10, paidAt: '2026-12-17T08:00:00Z' }],
  });
  getOrderDetail.mockResolvedValue({
    order: {
      id: '42',
      total: 10,
      items: [{ name: 'Burger', quantity: 1, unitPrice: 10, notes: 'no onion' }],
      notes: 'Ring twice\nDelivery address: 12 Hamra Street\nDisplay currency: USD',
    },
  });
  render(<ReceiptList />);
  fireEvent.click(await screen.findByText(/ORD-42/));

  for (const words of ['no onion', 'Ring twice', '12 Hamra Street']) {
    expect(await screen.findByText(words)).toBeTruthy();
  }
});

it('heads the receipt with the workspace name when the till has none', async () => {
  useUserStore.setState({ businessId: '7', businessProfile: { id: '7', accountName: 'Voxire' } });
  listReceipts.mockResolvedValue({
    receipts: [{ id: '43', orderNumber: 'ORD-43', total: 10, paidAt: '2026-12-17T08:00:00Z' }],
  });
  getOrderDetail.mockResolvedValue({
    order: { id: '43', total: 10, items: [{ name: 'Burger', quantity: 1, unitPrice: 10 }] },
  });
  render(<ReceiptList />);
  fireEvent.click(await screen.findByText(/ORD-43/));

  expect(await screen.findByText('Voxire')).toBeTruthy();
  expect(screen.queryByText('My Business')).toBeNull();
});

it('takes the payment of a server receipt from the order, so an unpaid one shows none', async () => {
  listReceipts.mockResolvedValue({
    receipts: [
      { id: '44', orderNumber: 'ORD-44', total: 4.5, paymentMethod: 'cash', createdAt: '2026-12-17T08:00:00Z' },
    ],
  });
  getOrderDetail.mockResolvedValue({
    order: {
      id: '44',
      total: 4.5,
      paymentMethod: 'cash',
      paymentStatus: 'unpaid',
      amountPaid: 0,
      items: [{ name: 'Burger', quantity: 1, unitPrice: 4.5 }],
    },
  });
  render(<ReceiptList />);
  fireEvent.click(await screen.findByText(/ORD-44/));

  expect(await screen.findByText('NOT PAID')).toBeTruthy();
  expect(screen.queryByText('cash')).toBeNull();
});

it('shows what the customer wrote on a receipt this till kept', async () => {
  useReceiptsStore.getState().add({
    id: '43',
    orderId: 'ORD-43',
    total: 10,
    printedAt: '2026-12-17T08:00:00Z',
    items: [{ name: 'Burger', qty: 1, price: 10, note: 'no onion' }],
    note: 'Ring twice',
    payments: [],
  });
  render(<ReceiptList />);
  fireEvent.click(await screen.findByText(/ORD-43/));

  expect(screen.getByText('no onion')).toBeTruthy();
  expect(screen.getByText('Ring twice')).toBeTruthy();
  expect(getOrderDetail).not.toHaveBeenCalled();
});

it('marks a sale this till kept as refunded, on screen and on the reprint', async () => {
  useReceiptsStore.getState().add({
    id: '45',
    orderId: 'ORD-45',
    total: 10,
    printedAt: '2026-12-17T08:00:00Z',
    items: [{ name: 'Burger', qty: 1, price: 10 }],
    payments: [{ id: 'p1', method: 'cash', amount: 10, createdAt: '2026-12-17T08:00:00Z' }],
    paymentStatus: 'paid',
  });
  listReceipts.mockResolvedValue({
    receipts: [
      { id: '45', orderNumber: 'ORD-45', total: 10, paymentMethod: 'cash', paymentStatus: 'refunded' },
    ],
  });
  const { container } = render(<ReceiptList />);
  fireEvent.click(await screen.findByText(/ORD-45/));

  // The Print button prints this element as it stands.
  expect(container.querySelector('#receipt-target')?.textContent).toContain('REFUNDED');
  expect(getOrderDetail).not.toHaveBeenCalled();
  expect(screen.getByText(/Burger/)).toBeTruthy();
});
