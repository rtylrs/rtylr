import React, { type ReactNode } from 'react';
import { act, render, screen, fireEvent, within } from '@testing-library/react';
import { afterEach, describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('react-i18next', () => ({
  Trans: ({ i18nKey, components }: { i18nKey: string; components: Record<string, ReactNode> }) => (
    <>
      {i18nKey} {Object.values(components)}
    </>
  ),
  useTranslation: () => ({
    t: (key: string, opts?: { status?: string }) => (opts?.status ? `${key}:${opts.status}` : key),
  }),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

type Order = {
  id: string;
  status: string;
  paymentStatus?: string;
  subtotal: number;
  total: number;
  createdAt: string;
  customerName?: string;
  customerEmail?: string;
  items?: Array<{
    id?: string;
    name: string;
    quantity: number;
    price: number;
    total?: number;
  }>;
};

type OrderPage = {
  orders: Order[];
  total: number;
  hasMore: boolean;
  page: number;
  pageSize: number;
};

const ordersData = vi.hoisted(() => ({
  data: { orders: [], total: 0, hasMore: false, page: 1, pageSize: 50 } as OrderPage,
  isLoading: false,
  isError: false,
  refetch: vi.fn(),
}));

const updateStatusMutate = vi.hoisted(() => vi.fn());
const updateStatus = vi.hoisted(() => ({ isPending: false }));
const cancelOrder = vi.hoisted(() => vi.fn());

vi.mock('../../shared/hooks/queries/useOrders', () => ({
  useOrders: () => ordersData,
  useUpdateOrderStatus: () => ({ mutate: updateStatusMutate, ...updateStatus }),
  useCancelOrder: () => ({ mutateAsync: cancelOrder, isPending: false }),
}));

import Orders from './Orders';

const setOrders = (orders: Order[], metadata: Partial<OrderPage> = {}) => {
  ordersData.data = {
    orders,
    total: metadata.total ?? orders.length,
    hasMore: metadata.hasMore ?? false,
    page: metadata.page ?? 1,
    pageSize: metadata.pageSize ?? 50,
  };
};

beforeEach(() => {
  vi.clearAllMocks();
  setOrders([]);
  ordersData.isLoading = false;
  ordersData.isError = false;
});

describe('Orders table empty state', () => {
  it('shows the illustration, title and a refresh call-to-action when there are no orders', () => {
    render(<Orders />);

    expect(screen.getByText('orders.emptyTitleAll')).toBeInTheDocument();
    expect(screen.getByText('orders.emptyDescription')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'common.refresh' })).toBeInTheDocument();
  });

  it('refetches the orders list when the refresh call-to-action is clicked', () => {
    render(<Orders />);

    fireEvent.click(screen.getByRole('button', { name: 'common.refresh' }));

    expect(ordersData.refetch).toHaveBeenCalledTimes(1);
  });

  it('renders the filtered-tab empty title with the status interpolated when a status tab is empty', () => {
    render(<Orders />);

    fireEvent.click(screen.getByRole('tab', { name: /Pending/i }));

    expect(screen.getByText('orders.emptyTitleFiltered:pending')).toBeInTheDocument();
  });

  it('does not show the empty state when there are orders', () => {
    setOrders([
      {
        id: '1',
        status: 'pending',
        subtotal: 10,
        total: 11,
        createdAt: new Date().toISOString(),
      },
    ]);
    render(<Orders />);

    expect(screen.queryByText('orders.emptyTitleAll')).not.toBeInTheDocument();
  });

  it('renders subtotal and total as the major units the POS sends', () => {
    setOrders([
      {
        id: '7',
        status: 'pending',
        subtotal: 10,
        total: 12.5,
        createdAt: new Date().toISOString(),
      },
    ]);
    render(<Orders />);

    expect(screen.getByText('$10.00')).toBeInTheDocument();
    expect(screen.getByText('$12.50')).toBeInTheDocument();
  });

  it('does not divide the total by a hundred', () => {
    setOrders([
      {
        id: '11',
        status: 'pending',
        subtotal: 1000,
        total: 1250,
        createdAt: new Date().toISOString(),
      },
    ]);
    render(<Orders />);

    expect(screen.getByText('$1,000.00')).toBeInTheDocument();
    expect(screen.getByText('$1,250.00')).toBeInTheDocument();
    expect(screen.queryByText('$10.00')).not.toBeInTheDocument();
    expect(screen.queryByText('$12.50')).not.toBeInTheDocument();
  });

  it('falls back to the raw status label in the detail dialog for unknown statuses', () => {
    setOrders([
      {
        id: '9',
        status: 'refunded',
        subtotal: 500,
        total: 500,
        createdAt: new Date().toISOString(),
      },
    ]);
    render(<Orders />);

    fireEvent.click(screen.getByRole('button', { name: 'View' }));

    expect(screen.getAllByText('refunded')).toHaveLength(2);
  });

  it('renders the detail line total without dividing by a hundred', () => {
    setOrders([
      {
        id: '8',
        status: 'completed',
        subtotal: 10,
        total: 25,
        createdAt: new Date().toISOString(),
        items: [{ id: 'i1', name: 'Kebab', quantity: 2, price: 10 }],
      },
    ]);
    render(<Orders />);

    fireEvent.click(screen.getByRole('button', { name: 'View' }));

    expect(screen.getAllByText('$10.00')).toHaveLength(2);
    expect(screen.getAllByText('$25.00')).toHaveLength(2);
    expect(screen.getByText('Kebab').closest('div.flex')).toHaveTextContent('$20.00');
  });

  it('uses the persisted line total for discounted or taxed items', () => {
    setOrders([
      {
        id: '12',
        status: 'completed',
        subtotal: 9,
        total: 9.9,
        createdAt: new Date().toISOString(),
        items: [{ id: 'i1', name: 'Discounted item', quantity: 1, price: 10, total: 9 }],
      },
    ]);
    render(<Orders />);

    fireEvent.click(screen.getByRole('button', { name: 'View' }));

    expect(screen.getByText('Discounted item').closest('div.flex')).toHaveTextContent('$9.00');
  });

  it('renders the detail line total without dividing by a hundred', () => {
    setOrders([
      {
        id: '13',
        status: 'completed',
        subtotal: 1500,
        total: 1500,
        createdAt: new Date().toISOString(),
        items: [{ id: 'i1', name: 'Catering tray', quantity: 3, price: 500 }],
      },
    ]);
    render(<Orders />);

    fireEvent.click(screen.getByRole('button', { name: 'View' }));

    expect(screen.getByText('Catering tray').closest('div.flex')).toHaveTextContent('$1,500.00');
  });

  it('uses the server continuation flag instead of guessing from a full page', () => {
    setOrders(
      Array.from({ length: 50 }, (_, index) => ({
        id: String(index + 1),
        status: 'pending',
        subtotal: 1,
        total: 1,
        createdAt: new Date().toISOString(),
      })),
      { hasMore: true, total: 51 }
    );
    render(<Orders />);

    expect(screen.getByRole('button', { name: 'common.pagination.next' })).toBeEnabled();
  });

  it('opens an order on Close, never on the button that cancels it', () => {
    setOrders([
      {
        id: '14',
        status: 'pending',
        subtotal: 10,
        total: 11,
        createdAt: new Date().toISOString(),
      },
    ]);
    render(<Orders />);

    fireEvent.click(screen.getByRole('button', { name: 'View' }));

    expect(screen.getByRole('button', { name: 'Cancel Order' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Close' })).toHaveFocus();
    expect(updateStatusMutate).not.toHaveBeenCalled();
  });
});

describe('Orders status buttons', () => {
  const order = (id: string, status = 'pending'): Order => ({
    id,
    status,
    subtotal: 10,
    total: 11,
    createdAt: '2026-03-11T11:40:00Z',
  });
  const press = (name: string) => fireEvent.click(screen.getByRole('button', { name }));
  const wait = (ms: number) => act(() => vi.advanceTimersByTime(ms));

  beforeEach(() => {
    vi.useFakeTimers();
    updateStatusMutate.mockImplementation((_change, { onSuccess }) => onSuccess());
  });

  afterEach(() => {
    vi.useRealTimers();
    updateStatusMutate.mockReset();
    updateStatus.isPending = false;
  });

  it('ignores Confirm order right after the order opens, then sends it once', () => {
    setOrders([order('14')]);
    render(<Orders />);
    press('View');

    press('Confirm order');
    wait(400);
    press('Confirm order');
    expect(updateStatusMutate).not.toHaveBeenCalled();

    wait(200);
    press('Confirm order');
    expect(updateStatusMutate).toHaveBeenCalledTimes(1);
    expect(updateStatusMutate.mock.calls[0][0]).toEqual({ id: '14', status: 'confirmed' });
  });

  it('ignores Start preparing right after the order was confirmed', () => {
    setOrders([order('14')]);
    render(<Orders />);
    press('View');
    wait(600);
    press('Confirm order');
    expect(updateStatusMutate).toHaveBeenCalledTimes(1);

    press('Start preparing');
    wait(400);
    press('Start preparing');
    expect(updateStatusMutate).toHaveBeenCalledTimes(1);

    wait(200);
    press('Start preparing');
    expect(updateStatusMutate).toHaveBeenCalledTimes(2);
  });

  it('waits again when another order opens', () => {
    setOrders([order('14'), order('15')]);
    render(<Orders />);
    fireEvent.click(screen.getAllByRole('button', { name: 'View' })[0]);
    wait(600);
    press('Close');
    wait(600);
    fireEvent.click(screen.getAllByRole('button', { name: 'View' })[1]);

    press('Confirm order');

    expect(updateStatusMutate).not.toHaveBeenCalled();
  });

  it('keeps a late answer about one order off the order that is open now', () => {
    updateStatusMutate.mockReset();
    setOrders([order('14'), order('15')]);
    render(<Orders />);
    fireEvent.click(screen.getAllByRole('button', { name: 'View' })[0]);
    wait(600);
    press('Confirm order');
    const [, { onSuccess }] = updateStatusMutate.mock.calls[0];
    press('Close');
    fireEvent.click(screen.getAllByRole('button', { name: 'View' })[1]);
    wait(600);

    act(() => onSuccess());

    const dialog = within(screen.getByRole('dialog', { name: 'Order #15' }));
    expect(dialog.getByText('Pending')).toBeInTheDocument();
    expect(dialog.queryByRole('button', { name: 'Start preparing' })).not.toBeInTheDocument();
    // Nothing changed under the finger, so the tap counts at once.
    press('Confirm order');
    expect(updateStatusMutate).toHaveBeenCalledTimes(2);
    expect(updateStatusMutate.mock.calls[1][0]).toEqual({ id: '15', status: 'confirmed' });
  });

  it('can be used again at once after a change failed', () => {
    updateStatusMutate.mockReset();
    setOrders([order('14')]);
    const { rerender } = render(<Orders />);
    press('View');
    wait(600);
    press('Confirm order');
    updateStatus.isPending = true;
    rerender(<Orders />);
    expect(screen.getByRole('button', { name: 'Confirm order' })).toBeDisabled();

    updateStatus.isPending = false;
    rerender(<Orders />);
    press('Confirm order');

    expect(updateStatusMutate).toHaveBeenCalledTimes(2);
    expect(updateStatusMutate.mock.calls[1][0]).toEqual({ id: '14', status: 'confirmed' });
  });
});

describe('Orders focus after an order closes', () => {
  const orders: Order[] = ['14', '15'].map((id) => ({
    id,
    status: 'pending',
    subtotal: 10,
    total: 11,
    createdAt: '2026-03-11T11:40:00Z',
  }));

  it('returns to the View button of that order', async () => {
    setOrders(orders);
    render(<Orders />);
    const view = screen.getAllByRole('button', { name: 'View' })[1];
    fireEvent.click(view);

    fireEvent.click(screen.getByRole('button', { name: 'Close' }));

    await vi.waitFor(() => expect(view).toHaveFocus());
  });

  it('goes to the selected tab when the order has left the list', async () => {
    setOrders(orders);
    const { rerender } = render(<Orders />);
    fireEvent.click(screen.getByRole('tab', { name: /Pending/ }));
    fireEvent.click(screen.getAllByRole('button', { name: 'View' })[1]);
    setOrders([orders[0], { ...orders[1], status: 'confirmed' }]);
    rerender(<Orders />);

    fireEvent.click(screen.getByRole('button', { name: 'Close' }));

    await vi.waitFor(() => expect(screen.getByRole('tab', { name: /Pending/ })).toHaveFocus());
  });
});

describe('Cancelling an order', () => {
  const press = (name: string) => fireEvent.click(screen.getByRole('button', { name }));
  const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
  const question = () => screen.queryByRole('dialog', { name: /orders\.cancel\.title/ });

  const openAndAsk = async () => {
    setOrders([
      { id: '14', status: 'pending', subtotal: 10, total: 11, createdAt: '2026-03-11T11:40:00Z' },
    ]);
    render(<Orders />);
    press('View');
    await wait(600);
    press('Cancel Order');
    await wait(600);
  };

  beforeEach(() => {
    vi.useFakeTimers();
    cancelOrder.mockReset().mockResolvedValue({ status: 'cancelled' });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('asks first, naming the order with its number left to right', async () => {
    await openAndAsk();

    expect(updateStatusMutate).not.toHaveBeenCalled();
    expect(cancelOrder).not.toHaveBeenCalled();
    expect(question()).toHaveAccessibleName('orders.cancel.title #14');
    expect(within(question()!).getByText('#14')).toHaveAttribute('dir', 'ltr');
    expect(screen.getByRole('button', { name: 'orders.cancel.keep' })).toHaveFocus();
  });

  it('does not ask when the tap is the second half of a double tap', async () => {
    setOrders([
      { id: '14', status: 'pending', subtotal: 10, total: 11, createdAt: '2026-03-11T11:40:00Z' },
    ]);
    render(<Orders />);
    press('View');
    press('Cancel Order');
    expect(question()).not.toBeInTheDocument();
  });

  it('cancels once with the status the person saw, then shows the order as cancelled', async () => {
    await openAndAsk();
    press('orders.cancel.confirm');
    press('orders.cancel.confirm');
    await wait(0);
    await wait(0);

    expect(cancelOrder.mock.calls).toEqual([[{ id: '14', seenStatus: 'pending' }]]);
    expect(question()).not.toBeInTheDocument();
    const order = within(screen.getByRole('dialog', { name: 'Order #14' }));
    expect(order.getByText('Cancelled')).toBeInTheDocument();
    expect(order.getByRole('button', { name: 'Close' })).toHaveFocus();
  });

  it('shows the new status when the order moved on instead', async () => {
    cancelOrder.mockResolvedValue({ status: 'paid' });
    await openAndAsk();
    press('orders.cancel.confirm');
    await wait(0);
    await wait(0);

    const order = within(screen.getByRole('dialog', { name: 'Order #14' }));
    expect(order.getByText('Paid')).toBeInTheDocument();
    expect(order.queryByRole('button', { name: 'Cancel Order' })).not.toBeInTheDocument();
  });

  it('shows why it cannot be cancelled once the order turns out to be paid', async () => {
    cancelOrder.mockResolvedValue({ status: 'ready', paymentStatus: 'paid' });
    await openAndAsk();
    press('orders.cancel.confirm');
    await wait(0);
    await wait(0);

    const order = within(screen.getByRole('dialog', { name: 'Order #14' }));
    expect(order.getByText('orders.cancel.refundFirst')).toBeInTheDocument();
    expect(order.queryByRole('button', { name: 'Cancel Order' })).not.toBeInTheDocument();
    expect(order.getByRole('button', { name: 'Close' })).toHaveFocus();
  });

  it.each([
    ['paid', false],
    ['partial', false],
    ['unpaid', true],
    ['refunded', true],
    ['', true],
  ])('says before asking whether an order that is "%s" can be cancelled', (payment, can) => {
    setOrders([
      {
        id: '14',
        status: 'ready',
        paymentStatus: payment,
        subtotal: 10,
        total: 11,
        createdAt: '2026-03-11T11:40:00Z',
      },
    ]);
    render(<Orders />);
    press('View');

    expect(screen.queryAllByRole('button', { name: 'Cancel Order' })).toHaveLength(can ? 1 : 0);
    expect(screen.queryAllByText('orders.cancel.refundFirst')).toHaveLength(can ? 0 : 1);
  });

  it('keeps the order as it was after a failure', async () => {
    cancelOrder.mockRejectedValue(new Error('no'));
    await openAndAsk();
    press('orders.cancel.confirm');
    await wait(0);
    await wait(0);

    expect(question()).not.toBeInTheDocument();
    const order = within(screen.getByRole('dialog', { name: 'Order #14' }));
    expect(order.getByText('Pending')).toBeInTheDocument();
    expect(order.getByRole('button', { name: 'Cancel Order' })).toHaveFocus();
  });

  it('leaves the other status button alone when a second tap follows Keep order', async () => {
    await openAndAsk();
    press('orders.cancel.keep');
    press('Confirm order');
    expect(updateStatusMutate).not.toHaveBeenCalled();

    await wait(600);
    press('Confirm order');
    expect(updateStatusMutate).toHaveBeenCalledTimes(1);
    expect(cancelOrder).not.toHaveBeenCalled();
  });
});
