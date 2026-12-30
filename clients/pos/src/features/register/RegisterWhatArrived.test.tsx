import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { toastMock, syncMovement, listOrders } = vi.hoisted(() => ({
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
  syncMovement: vi.fn(async () => undefined),
  listOrders: vi.fn(),
}));

vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ title, children }: { title: string; children: React.ReactNode }) => (
    <div>
      <h1>{title}</h1>
      {children}
    </div>
  ),
}));
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash: vi.fn(async () => Promise.reject(new TypeError('Failed to fetch'))) }));
vi.mock('../close-session/closeSessionWorkflow', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../close-session/closeSessionWorkflow')>()),
  resolveOpenSessionId: vi.fn(async () => 10),
}));
vi.mock('../cash-drop/cashMovementQueueSync', () => ({ syncCashMovementWithApi: syncMovement }));
// The business never chose, so the till offers every type it knows.
vi.mock('./useRegisterTypeSelection', () => ({
  useRegisterTypeSelection: () => ({ enabled: undefined, loading: false }),
}));
vi.mock('../../shared/services/reasons/useReasonList', () => ({
  useReasonList: () => ({ list: { kind: 'cash', reasons: [] }, loading: false, failed: false }),
}));
vi.mock('@voxire/voxie/pos/purchase_order/v1/client', () => ({
  PurchaseOrderServiceClient: class {
    listRegisterOpenPurchaseOrders = listOrders;
  },
}));

import RegisterScreen from './index';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import { useExpenseCategoryStore } from '../../shared/stores/expenseCategoryStore';
import { useRegisterSupplierStore } from '../../shared/stores/registerSupplierStore';
import { useRegisterProductStore } from '../../shared/stores/registerProductStore';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { switchLanguage } from '../../test/i18n';

const refreshProducts = vi.fn(async () => undefined);

const ORDER = {
  id: '77',
  poNumber: 'PO-0077',
  expectedDelivery: '2026-12-24',
  items: [
    {
      id: '701',
      productId: '51',
      productName: 'Milk',
      unit: 'l',
      quantityOrdered: '12.000',
      quantityReceived: '2.000',
      quantityExpected: '10.000',
    },
    {
      id: '702',
      productId: '53',
      productName: 'Paper cups',
      unit: 'pcs',
      quantityOrdered: '100.000',
      quantityReceived: '100.000',
      quantityExpected: '0.000',
    },
  ],
};

function openPaySupplier(supplier: RegExp | 'new' = /^Abu Ali Dairy/): void {
  render(<RegisterScreen />);
  fireEvent.click(screen.getByRole('button', { name: /^Pay a supplier/ }));
  if (supplier === 'new') {
    fireEvent.change(screen.getByLabelText('Supplier'), { target: { value: 'Hamra Fresh' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add “Hamra Fresh”' }));
  } else {
    fireEvent.change(screen.getByLabelText('Supplier'), { target: { value: 'a' } });
    fireEvent.click(screen.getByRole('button', { name: supplier }));
  }
  fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '40' } });
}

const addProduct = (text: string, name: RegExp): void => {
  fireEvent.change(screen.getByLabelText('Add a product'), { target: { value: text } });
  fireEvent.click(screen.getByRole('button', { name }));
};

const lineOf = (name: string): HTMLElement => screen.getByText(name).closest('li') as HTMLElement;

const save = (): void => {
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
};

const sent = (): Record<string, unknown> =>
  (syncMovement.mock.calls[0] as unknown as [string, Record<string, unknown>])[1];

describe('Register what arrived', () => {
  beforeEach(() => {
    useTillCurrencyStore.setState({
      base: { code: 'USD', minorUnits: 2, rate: '1' },
      currencies: [{ code: 'USD', minorUnits: 2, rate: '1' }],
      drawerCurrency: 'USD',
      refresh: vi.fn(async () => undefined),
    });
    useExpenseCategoryStore.setState({ categories: [], refresh: vi.fn(async () => undefined) });
    useRegisterSupplierStore.setState({
      suppliers: [
        { id: '1', name: 'Abu Ali Dairy', phone: '' },
        { id: '2', name: 'Bekaa Bakery', phone: '' },
      ],
      refresh: vi.fn(async () => undefined),
    });
    useRegisterProductStore.setState({
      products: [
        { id: '51', name: 'Milk', sku: 'MLK', unit: 'l' },
        { id: '52', name: 'Sugar', sku: '', unit: 'kg' },
      ],
      refresh: refreshProducts,
    });
    listOrders.mockResolvedValue({ purchaseOrders: [ORDER], hasMore: false });
    resetTradeDrawer();
    openTradeDrawer(10, '7', 4);
    useCashDrawerStore.setState({ sessionId: 10, movements: [], openingFloat: 100 });
    useCashMovementQueueStore.setState({ queue: [] });
  });

  afterEach(async () => {
    cleanup();
    resetTradeDrawer();
    vi.clearAllMocks();
    await switchLanguage('en');
  });

  it('reads the products when the screen opens', () => {
    render(<RegisterScreen />);
    expect(refreshProducts).toHaveBeenCalledWith(4);
  });

  it('is offered with a supplier payment only', () => {
    render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: /^Expense/ }));
    expect(screen.queryByLabelText('Add a product')).toBeNull();
  });

  it('adds products from the list the till keeps, offline too, and sends them', async () => {
    refreshProducts.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    openPaySupplier();
    addProduct('sug', /^Sugar/);
    const sugar = lineOf('Sugar');
    fireEvent.change(within(sugar).getByLabelText('Quantity'), { target: { value: '2,5' } });
    fireEvent.change(within(sugar).getByLabelText('Unit cost'), { target: { value: '3' } });
    addProduct('mlk', /^Milk/);
    save();

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(sent().items).toEqual([
      { product_id: '52', quantity: '2.5', unit_cost: '3' },
      { product_id: '51', quantity: '1' },
    ]);
    expect(sent()).not.toHaveProperty('purchase_order_id');
    // Ready for the next payment.
    await waitFor(() => expect(screen.queryByText('Sugar')).toBeNull());
  });

  it('sends lira and large quantities typed with commas at their full value', async () => {
    openPaySupplier();
    addProduct('sug', /^Sugar/);
    const sugar = lineOf('Sugar');
    fireEvent.change(within(sugar).getByLabelText('Quantity'), { target: { value: '1,000' } });
    fireEvent.change(within(sugar).getByLabelText('Unit cost'), { target: { value: '1,500' } });
    save();

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(sent().items).toEqual([{ product_id: '52', quantity: '1000', unit_cost: '1500' }]);
  });

  it.each([
    ['en', 'Save', null],
    ['ar', 'حفظ', null],
    ['fr', 'Enregistrer', 'Un coût unitaire comme 1,500 peut se lire de deux façons. Saisissez 1500 pour mille cinq cents, ou 1.500 pour un et demi.'],
  ] as const)('sends a unit cost of 1,500 only when it reads one way (%s)', async (language, saveLabel, refused) => {
    openPaySupplier();
    addProduct('sug', /^Sugar/);
    fireEvent.change(within(lineOf('Sugar')).getByLabelText('Unit cost'), { target: { value: '1,500' } });
    await switchLanguage(language);
    fireEvent.click(screen.getByRole('button', { name: saveLabel }));

    if (refused) {
      expect(toastMock.error).toHaveBeenCalledWith(refused);
      expect(syncMovement).not.toHaveBeenCalled();
    } else {
      await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
      expect(sent().items).toEqual([{ product_id: '52', quantity: '1', unit_cost: '1500' }]);
    }
  });

  it.each([
    ['en', 'Save', null],
    ['ar', 'حفظ', null],
    ['fr', 'Enregistrer', 'Une quantité comme 1,125 peut se lire de deux façons. Saisissez 1125 pour mille cent vingt-cinq, ou 1.125 pour un peu plus d’un.'],
  ] as const)('sends a quantity of 1,000 only when it reads one way (%s)', async (language, saveLabel, refused) => {
    openPaySupplier();
    addProduct('sug', /^Sugar/);
    fireEvent.change(within(lineOf('Sugar')).getByLabelText('Quantity'), { target: { value: '1,000' } });
    await switchLanguage(language);
    fireEvent.click(screen.getByRole('button', { name: saveLabel }));

    if (refused) {
      expect(toastMock.error).toHaveBeenCalledWith(refused);
      expect(syncMovement).not.toHaveBeenCalled();
    } else {
      await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
      expect(sent().items).toEqual([{ product_id: '52', quantity: '1000' }]);
    }
  });

  it('shows each typed value as the till reads it, once it holds a comma or a point', () => {
    useTillCurrencyStore.setState({ drawerCurrency: 'KWD' });
    openPaySupplier();
    addProduct('sug', /^Sugar/);
    const sugar = lineOf('Sugar');
    const quantity = within(sugar).getByLabelText('Quantity');
    const cost = within(sugar).getByLabelText('Unit cost');
    const readAs = (field: HTMLElement) =>
      (field.getAttribute('aria-describedby') ?? '').split(' ')
        .map((id) => document.getElementById(id)).find((el) => el?.getAttribute('role') === 'status')
        ?.textContent?.replace(/\u00a0/g, ' ');
    expect(readAs(quantity)).toBe('');

    for (const [typed, shown] of [
      ['1.125', '= 1.125 kg'], ['1,125', '= 1125 kg'], ['2,5', '= 2.5 kg'], ['12', ''], ['1,50,000', ''],
    ]) {
      fireEvent.change(quantity, { target: { value: typed } });
      expect(readAs(quantity)).toBe(shown);
    }
    for (const [typed, shown] of [
      ['1,500', '= 1500 KWD'], ['1.500', '= 1.5 KWD'], ['89,500,000', '= 89 500 000 KWD'], ['', ''],
    ]) {
      fireEvent.change(cost, { target: { value: typed } });
      expect(readAs(cost)).toBe(shown);
    }
  });

  it('keeps an order quantity with three decimals in French', async () => {
    listOrders.mockResolvedValue({
      purchaseOrders: [{ ...ORDER, items: [{ ...ORDER.items[0], quantityExpected: '10.125' }] }],
      hasMore: false,
    });
    openPaySupplier();
    fireEvent.click(screen.getByRole('button', { name: 'Pick an open order' }));
    fireEvent.click(await screen.findByRole('button', { name: /PO-0077/ }));
    await switchLanguage('fr');
    fireEvent.click(screen.getByRole('button', { name: 'Enregistrer' }));

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(sent().items).toEqual([expect.objectContaining({ product_id: '51', quantity: '10.125' })]);
  });

  it('sends no goods when nothing arrived', async () => {
    openPaySupplier();
    save();
    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(sent()).not.toHaveProperty('items');
  });

  it('asks for how much arrived before anything is sent', () => {
    openPaySupplier();
    addProduct('sug', /^Sugar/);
    fireEvent.change(within(lineOf('Sugar')).getByLabelText('Quantity'), { target: { value: '0' } });
    save();
    expect(toastMock.error).toHaveBeenCalledWith('Enter how much of each product arrived, or remove the line.');
    expect(syncMovement).not.toHaveBeenCalled();
  });

  it('removes a line', () => {
    openPaySupplier();
    addProduct('sug', /^Sugar/);
    fireEvent.click(screen.getByRole('button', { name: 'Remove Sugar' }));
    expect(screen.queryByText('Sugar')).toBeNull();
  });

  it('fills the lines an open order still expects and confirms it with what came', async () => {
    openPaySupplier();
    fireEvent.click(screen.getByRole('button', { name: 'Pick an open order' }));
    await waitFor(() => expect(listOrders).toHaveBeenCalledTimes(1));
    expect(listOrders.mock.calls[0][0]).toEqual({ locationId: '4', supplierId: '1', page: 1, pageSize: 20 });
    fireEvent.click(await screen.findByRole('button', { name: /^PO-0077/ }));

    expect(screen.getByText('Order PO-0077')).toBeTruthy();
    // A line with nothing left to come is not offered.
    expect(screen.queryByText('Paper cups')).toBeNull();
    const milk = within(lineOf('Milk')).getByLabelText('Quantity') as HTMLInputElement;
    expect(milk.value).toBe('10');
    fireEvent.change(milk, { target: { value: '8' } });
    save();

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(sent()).toMatchObject({
      purchase_order_id: '77',
      items: [{ product_id: '51', quantity: '8', purchase_order_item_id: '701' }],
    });
  });

  it('refuses an order that would pass 100 lines, and keeps the lines typed by hand', async () => {
    const big = {
      ...ORDER,
      id: '79',
      poNumber: 'PO-0079',
      items: Array.from({ length: 100 }, (_, n) => ({
        id: String(900 + n),
        productId: String(1000 + n),
        productName: `Part ${n}`,
        unit: 'pcs',
        quantityOrdered: '1.000',
        quantityReceived: '0.000',
        quantityExpected: '1.000',
      })),
    };
    listOrders.mockResolvedValue({ purchaseOrders: [big], hasMore: false });
    openPaySupplier();
    addProduct('sug', /^Sugar/);
    fireEvent.click(screen.getByRole('button', { name: 'Pick an open order' }));
    fireEvent.click(await screen.findByRole('button', { name: /^PO-0079/ }));

    expect(screen.getByRole('alert').textContent).toMatch(/come to 101 lines, and an entry takes at most 100/);
    expect(screen.queryByText('Order PO-0079')).toBeNull();
    expect(screen.queryByText('Part 0')).toBeNull();
    expect(screen.getByText('Sugar')).toBeTruthy();
  });

  it('shows more open orders when the supplier has more than one page', async () => {
    const next = { ...ORDER, id: '78', poNumber: 'PO-0078', expectedDelivery: '' };
    listOrders
      .mockResolvedValueOnce({ purchaseOrders: [ORDER], hasMore: true })
      .mockResolvedValueOnce({ purchaseOrders: [next], hasMore: false });
    openPaySupplier();
    fireEvent.click(screen.getByRole('button', { name: 'Pick an open order' }));
    await screen.findByRole('button', { name: /^PO-0077/ });
    fireEvent.click(screen.getByRole('button', { name: 'Show more orders' }));

    fireEvent.click(await screen.findByRole('button', { name: /^PO-0078/ }));
    expect(listOrders.mock.calls[1][0]).toEqual({ locationId: '4', supplierId: '1', page: 2, pageSize: 20 });
    expect(screen.getByText('Order PO-0078')).toBeTruthy();
  });

  it('says an order needs a connection, and still takes products by hand', async () => {
    listOrders.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    openPaySupplier();
    fireEvent.click(screen.getByRole('button', { name: 'Pick an open order' }));
    expect(await screen.findByText(/Picking an order needs a connection/)).toBeTruthy();
    addProduct('sug', /^Sugar/);
    expect(screen.getByText('Sugar')).toBeTruthy();
  });

  it('offers no order for a supplier typed by name, which has none yet', () => {
    openPaySupplier('new');
    expect(screen.queryByRole('button', { name: 'Pick an open order' })).toBeNull();
    expect(screen.getByLabelText('Add a product')).toBeTruthy();
  });

  it('drops the order when the supplier changes, and keeps lines typed by hand', async () => {
    openPaySupplier();
    addProduct('sug', /^Sugar/);
    fireEvent.click(screen.getByRole('button', { name: 'Pick an open order' }));
    fireEvent.click(await screen.findByRole('button', { name: /^PO-0077/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Change supplier' }));

    expect(screen.queryByText('Order PO-0077')).toBeNull();
    expect(screen.queryByText('Milk')).toBeNull();
    expect(screen.getByText('Sugar')).toBeTruthy();
  });

  it('keeps the goods with a payment queued offline', async () => {
    syncMovement.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    openPaySupplier();
    addProduct('sug', /^Sugar/);
    save();

    await waitFor(() => expect(toastMock.warning).toHaveBeenCalled());
    expect(useCashMovementQueueStore.getState().queue).toMatchObject([
      { action: 'expense', payload: { supplier_id: '1', items: [{ product_id: '52', quantity: '1' }] } },
    ]);
  });

  it('renders in Arabic', async () => {
    await switchLanguage('ar');
    render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: /^الدفع لمورّد/ }));
    expect(screen.getByText('ما الذي وصل')).toBeTruthy();
    expect(screen.getByLabelText('أضف منتجًا')).toBeTruthy();
  });
});
