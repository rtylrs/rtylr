/**
 * The "By amount" split summed each field with parseFloat, which stops at the
 * first character it cannot parse. In a French terminal "12,50" summed as 12,
 * so the screen showed a sum 100x below what the operator had typed and would
 * have split a ticket that does not add up. The mode cannot reach the API
 * today - confirm() returns early unless the mode is 'seat' - so this is a
 * landmine, not yet a live charge, and it is fixed here so it is not one when
 * the mode ships.
 */
import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const splitOrder = vi.hoisted(() => vi.fn());
const createOrder = vi.hoisted(() => vi.fn());
const getOrderDetail = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const routeParams = vi.hoisted(() => ({ orderId: '42' as string | undefined }));
const toastMock = vi.hoisted(() => ({ error: vi.fn(), success: vi.fn(), warning: vi.fn() }));
const cartState = vi.hoisted(() => ({
  items: [] as Array<Record<string, unknown>>,
  total: () => 25,
  serverOrderId: 42 as number | null,
  setServerOrderId: vi.fn(),
  clearCart: vi.fn(),
  newOrder: vi.fn(),
  removeItem: vi.fn(),
  customerId: null as number | null,
  customerName: null as string | null,
  orderType: 'dine_in',
  tableId: null as number | null,
  notes: '',
  kitchenNotes: '',
}));
let currentLanguage = 'en';

vi.mock('@voxire/api', () => ({
  createOneKitClient: (client: { name?: string }) =>
    client.name === 'OrderServiceClient'
      ? { createOrder, getOrderDetail }
      : { splitOrder },
}));

vi.mock('react-router-dom', () => ({
  useNavigate: () => navigate,
  useParams: () => routeParams,
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    i18n: { resolvedLanguage: currentLanguage, language: currentLanguage },
  }),
}));

vi.mock('sonner', () => ({
  toast: toastMock,
}));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

vi.mock('../../shared/stores/cartStore', () => ({
  useCartStore: (selector: (state: unknown) => unknown) => selector(cartState),
}));

vi.mock('../../shared/stores/settingsStore', () => ({
  useSettingsStore: (selector: (state: unknown) => unknown) =>
    selector({ features: { tables: true } }),
}));

vi.mock('../../shared/stores/terminalContextStore', () => ({
  useTerminalContextStore: (selector: (state: unknown) => unknown) =>
    selector({ locationId: 7 }),
}));

vi.mock('../close-session/closeSessionWorkflow', () => ({
  resolveOpenSessionId: vi.fn(() => Promise.resolve(9)),
}));

vi.mock('../orders/orderCompatWorkflow', () => ({
  buildOrderCompatPayload: vi.fn(),
  buildResumeOrderPayload: vi.fn(),
  createOrderCompat: vi.fn(),
  persistResumedOrder: vi.fn(),
  requiresCompatOrder: () => false,
}));

import SplitBillScreen from './SplitBill';

/** Opens the amount mode and returns its inputs, left-to-right. */
function openAmountMode(): HTMLInputElement[] {
  render(<SplitBillScreen />);
  fireEvent.click(screen.getByText('By amount'));
  return screen.getAllByRole('spinbutton') as HTMLInputElement[];
}

describe('SplitBill amount mode', () => {
  beforeEach(() => {
    currentLanguage = 'en';
  });
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('sums a French amount at its true value, not at the truncated one', () => {
    currentLanguage = 'fr';
    const [first, second] = openAmountMode();

    fireEvent.change(first, { target: { value: '12,50' } });
    fireEvent.change(second, { target: { value: '12,50' } });

    // 12 + 12 = 24 read by parseFloat, against a $25.00 ticket.
    expect(Number.parseFloat('12,50')).toBe(12);
    expect(screen.getByText(/Sum:/).textContent).toContain('25.00');
    expect(screen.getByText(/Sum:/).textContent).not.toContain('24.00');
  });

  it('sums an English amount at its true value', () => {
    const [first, second] = openAmountMode();

    fireEvent.change(first, { target: { value: '12.50' } });
    fireEvent.change(second, { target: { value: '12.50' } });

    expect(screen.getByText(/Sum:/).textContent).toContain('25.00');
  });

  it('flags a genuine mismatch instead of hiding it', () => {
    const [first, second] = openAmountMode();

    fireEvent.change(first, { target: { value: '10' } });
    fireEvent.change(second, { target: { value: '10' } });

    expect(screen.getByText(/must match the total/)).toBeTruthy();
  });

  it('keeps the amount the operator typed on screen', () => {
    currentLanguage = 'fr';
    const [first] = openAmountMode();

    fireEvent.change(first, { target: { value: '12,50' } });

    expect(first.value).toBe('12,50');
  });

  it('reads a grouped French amount with its thousands separator', () => {
    currentLanguage = 'fr';
    const [first, second] = openAmountMode();

    fireEvent.change(first, { target: { value: '1.234,50' } });
    fireEvent.change(second, { target: { value: '0,00' } });

    expect(screen.getByText(/must match the total/)).toBeTruthy();
    expect(screen.getByText(/Sum:/).textContent).toContain('1,234.50');
  });

  it('still refuses to confirm an amount split that is not finished', () => {
    openAmountMode();

    const confirm = screen.getByText('Confirm Split') as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);
    expect(splitOrder).not.toHaveBeenCalled();
  });
});

describe('SplitBill new order confirm flow', () => {
  beforeEach(() => {
    currentLanguage = 'en';
    routeParams.orderId = 'current';
    cartState.serverOrderId = null;
    cartState.items = [
      {
        id: 'local-1',
        lineId: 'local-1',
        productId: 101,
        name: 'Espresso',
        unitPrice: 4,
        price: 4,
        quantity: 1,
        modifiers: [],
        discountPct: 0,
        discountAmount: 0,
        taxRate: 0,
        status: 'pending',
      },
      {
        id: 'local-2',
        lineId: 'local-2',
        productId: 102,
        name: 'Croissant',
        unitPrice: 5,
        price: 5,
        quantity: 1,
        modifiers: [],
        discountPct: 0,
        discountAmount: 0,
        taxRate: 0,
        status: 'pending',
      },
    ];
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
    routeParams.orderId = '42';
    cartState.serverOrderId = 42;
    cartState.items = [];
  });

  it('saves a new order, splits it on the server, clears cart, and navigates to pay ticket 1', async () => {
    createOrder.mockResolvedValue({ orderId: '300', orderNumber: 'ORD-300' });
    getOrderDetail.mockResolvedValue({
      order: {
        id: '300',
        items: [
          { id: '901', menuItemId: '101', name: 'Espresso', quantity: 1 },
          { id: '902', menuItemId: '102', name: 'Croissant', quantity: 1 },
        ],
      },
    });
    splitOrder.mockResolvedValue({ orderIds: ['501', '502'] });

    render(<SplitBillScreen />);
    const selects = screen.getAllByRole('combobox');
    fireEvent.change(selects[1], { target: { value: '1' } });
    fireEvent.click(screen.getByText('Confirm Split'));

    await waitFor(() => {
      expect(splitOrder).toHaveBeenCalledWith({
        orderId: '300',
        splits: [{ itemIds: ['901'] }, { itemIds: ['902'] }],
      });
    });

    expect(createOrder).toHaveBeenCalledTimes(1);
    expect(cartState.newOrder).toHaveBeenCalledTimes(1);
    expect(navigate).toHaveBeenCalledWith('/payment/501', {
      state: { splitTickets: ['501', '502'], splitIndex: 0 },
    });
  });
});
