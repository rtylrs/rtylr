import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const server = vi.hoisted(() => ({
  getOrderDetail: vi.fn(), processPayment: vi.fn(), getCurrentSession: vi.fn(), getGiftCardByCode: vi.fn(),
}));
const navigate = vi.hoisted(() => vi.fn());
const route = vi.hoisted(() => ({ state: null as unknown }));

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => server,
}));
vi.mock('react-router-dom', () => ({
  useNavigate: () => navigate,
  useParams: () => ({ orderId: '700' }),
  useLocation: () => route,
}));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

import { toast } from 'sonner';
import { switchLanguage } from '../../test/i18n';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import MultiPayment from './MultiPayment';

function ticket(total: number, parts: unknown) {
  route.state = { amountParts: parts };
  server.getOrderDetail.mockResolvedValue({
    order: {
      id: '700', orderNumber: 'ORD-700', type: 'delivery', status: 'pending',
      sessionId: '10', locationId: '1', subtotal: total, taxAmount: 0, total, items: [],
    },
  });
}

const pay = async (method: 'Cash' | 'Card') => {
  fireEvent.click(await screen.findByRole('button', { name: method }));
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
};
const payTyped = async (method: 'Cash' | 'Card', amount: string) => {
  fireEvent.click(await screen.findByRole('button', { name: method }));
  fireEvent.change(screen.getByRole('spinbutton'), { target: { value: amount } });
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
};
const payGift = async (balance: number) => {
  server.getGiftCardByCode.mockResolvedValue({ giftCard: { code: 'GC-1', currentBalance: balance, isActive: true } });
  fireEvent.click(await screen.findByRole('button', { name: 'Gift Card' }));
  fireEvent.change(screen.getByPlaceholderText(/Gift card code/), { target: { value: 'GC-1' } });
  fireEvent.click(screen.getByText('Verify'));
  await screen.findByText(/Available balance/);
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
};
const finalize = () => fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));

describe('paying an order split by amount', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetTradeDrawer();
    openTradeDrawer();
    server.getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: '10', locationId: '1' } });
    server.processPayment.mockReset().mockResolvedValue({ message: 'ok' });
  });

  afterEach(async () => {
    cleanup();
    resetTradeDrawer();
    await switchLanguage('en');
  });

  it('takes each part in turn and charges them together, once', async () => {
    ticket(3.5, ['2.00', '1.50']);
    render(<MultiPayment />);

    expect(await screen.findByText('Part 1 of 2: $2.00')).toBeTruthy();
    await pay('Cash');
    expect(screen.getByText('Part 2 of 2: $1.50')).toBeTruthy();
    expect((screen.getByRole('button', { name: /Finalize/ }) as HTMLButtonElement).disabled).toBe(true);
    await pay('Card');
    expect(screen.queryByText(/^Part /)).toBeNull();
    finalize();

    await waitFor(() => expect(navigate).toHaveBeenCalled());
    expect(server.processPayment).toHaveBeenCalledOnce();
    expect(server.processPayment.mock.calls[0][0]).toMatchObject({ orderId: '700', amountPaid: 3.5, cashAmount: 2 });
  });

  it('has charged no part when the payment is refused', async () => {
    ticket(3.5, ['2.00', '1.50']);
    server.processPayment.mockRejectedValue(Object.assign(new Error('refused'), { statusCode: 400 }));
    render(<MultiPayment />);
    await pay('Cash');
    await pay('Card');
    finalize();

    await waitFor(() => expect(toast.error).toHaveBeenCalled());
    expect(server.processPayment).toHaveBeenCalledOnce();
    expect(navigate).not.toHaveBeenCalled();
  });

  it('offers a removed part again, not another one', async () => {
    ticket(6, ['1.00', '2.00', '3.00']);
    render(<MultiPayment />);
    await pay('Cash');
    await pay('Cash');
    fireEvent.click(screen.getAllByRole('button', { name: 'Remove' })[0]);

    expect(screen.getByText('Part 1 of 3: $1.00')).toBeTruthy();
  });

  it('asks a guest only for the rest of the part after a gift card smaller than it', async () => {
    ticket(15, ['5.00', '5.00', '5.00']);
    render(<MultiPayment />);
    await payGift(2);

    expect(screen.getByText('Part 1 of 3: $3.00')).toBeTruthy();
    await pay('Cash');
    expect(screen.getByText('Part 2 of 3: $5.00')).toBeTruthy();
    await pay('Cash');
    expect(screen.getByText('Part 3 of 3: $5.00')).toBeTruthy();
  });

  it('keeps a first payment on its own part when it equals another part', async () => {
    ticket(8, ['5.00', '3.00']);
    render(<MultiPayment />);
    await payTyped('Cash', '3');

    expect(screen.getByText('Part 1 of 2: $2.00')).toBeTruthy();
    await pay('Card');
    expect(screen.getByText('Part 2 of 2: $3.00')).toBeTruthy();
  });

  it('takes one part in cash and card, and charges the exact total', async () => {
    ticket(1.4, ['0.70', '0.70']);
    render(<MultiPayment />);
    await payTyped('Cash', '0.1');
    expect(screen.getByText('Part 1 of 2: $0.60')).toBeTruthy();
    await pay('Card');
    expect(screen.getByText('Part 2 of 2: $0.70')).toBeTruthy();
    await pay('Cash');
    expect(screen.queryByText(/^Part /)).toBeNull();
    finalize();

    await waitFor(() => expect(server.processPayment).toHaveBeenCalledOnce());
    expect(server.processPayment.mock.calls[0][0]).toEqual(
      expect.objectContaining({ amountPaid: 1.4, cashAmount: 0.8 }));
    expect(server.processPayment.mock.calls[0][0]).not.toHaveProperty('part');
  });

  it('opens a part again for exactly the payment removed from it', async () => {
    ticket(10, ['5.00', '5.00']);
    render(<MultiPayment />);
    await payTyped('Cash', '2');
    await pay('Card');
    await pay('Cash');
    expect(screen.queryByText(/^Part /)).toBeNull();
    fireEvent.click(screen.getAllByRole('button', { name: 'Remove' })[1]);

    expect(screen.getByText('Part 1 of 2: $3.00')).toBeTruthy();
    await pay('Cash');
    expect(screen.queryByText(/^Part /)).toBeNull();
  });

  it('leaves the last guest less to pay when the first one paid more than the part', async () => {
    ticket(10, ['5.00', '5.00']);
    render(<MultiPayment />);
    await payTyped('Cash', '7');

    expect(screen.getByText('Part 2 of 2: $3.00')).toBeTruthy();
  });

  it.each([
    { total: 10, parts: ['3.34', '3.33', '3.33'] },
    { total: 100_000, parts: ['33334.00', '33333.00', '33333.00'] },
    { total: 0.3, parts: ['0.10', '0.20'] },
    { total: 1.14, parts: ['0.13', '1.01'] },
  ])('takes the exact total of $total in $parts', async ({ total, parts }) => {
    ticket(total, parts);
    render(<MultiPayment />);
    for (let i = 0; i < parts.length; i++) await pay('Cash');
    finalize();

    await waitFor(() => expect(server.processPayment).toHaveBeenCalledOnce());
    const { amountPaid, cashAmount } = server.processPayment.mock.calls[0][0];
    expect(amountPaid).toBe(total);
    expect(cashAmount).toBe(total);
  });

  it('drops the parts, and says so, when the order total is no longer theirs', async () => {
    ticket(4, ['2.00', '1.50']);
    render(<MultiPayment />);

    expect(await screen.findByText(/The order total is now \$4\.00/)).toBeTruthy();
    expect(screen.queryByText(/^Part /)).toBeNull();
    await pay('Cash');
    finalize();
    await waitFor(() => expect(server.processPayment).toHaveBeenCalledOnce());
    expect(server.processPayment.mock.calls[0][0]).toMatchObject({ amountPaid: 4 });
  });

  it.each([[null], ['2.00'], [['2.00']], [['2.00', 'x']], [['3.50', '0.00']], [['-1.00', '4.50']]])(
    'ignores parts it cannot read: %j',
    async (parts) => {
      ticket(3.5, parts);
      render(<MultiPayment />);
      await screen.findByRole('button', { name: 'Add Payment' });
      expect(screen.queryByText(/^Part /)).toBeNull();
    },
  );

  it('names the part in Arabic', async () => {
    await switchLanguage('ar');
    ticket(3.5, ['2.00', '1.50']);
    render(<MultiPayment />);

    const line = await screen.findByText(/الجزء/);
    expect(line.textContent?.replace(/[\u2068\u2069]/g, '')).toBe('الجزء 1 من 2: $2.00');
  });
});
