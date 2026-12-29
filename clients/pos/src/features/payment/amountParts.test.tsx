import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const server = vi.hoisted(() => ({ getOrderDetail: vi.fn(), processPayment: vi.fn(), getCurrentSession: vi.fn() }));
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
