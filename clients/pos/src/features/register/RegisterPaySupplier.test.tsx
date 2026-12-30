import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { toastMock, syncMovement, keepReceiptPhoto, forgetReceiptPhoto } = vi.hoisted(() => ({
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
  syncMovement: vi.fn(async () => undefined),
  keepReceiptPhoto: vi.fn(async () => undefined),
  forgetReceiptPhoto: vi.fn(async () => undefined),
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
  useReasonList: () => ({
    list: { kind: 'cash', reasons: [{ code: 'small_purchase' }] },
    loading: false,
    failed: false,
  }),
}));
vi.mock('./receipt/receiptPhotoQueue', () => ({ keepReceiptPhoto, forgetReceiptPhoto }));

import RegisterScreen from './index';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import { useExpenseCategoryStore } from '../../shared/stores/expenseCategoryStore';
import { useRegisterSupplierStore } from '../../shared/stores/registerSupplierStore';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { switchLanguage } from '../../test/i18n';

const refreshSuppliers = vi.fn(async () => undefined);

function openPaySupplier(): void {
  render(<RegisterScreen />);
  fireEvent.click(screen.getByRole('button', { name: /^Pay a supplier/ }));
}

const supplierSearch = (): HTMLElement => screen.getByLabelText('Supplier');

const typeSupplier = (text: string): void => {
  fireEvent.change(supplierSearch(), { target: { value: text } });
};

const amount = (value: string): void => {
  fireEvent.change(screen.getByLabelText('Amount'), { target: { value } });
};

const save = (): void => {
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
};

const sent = (): [string, Record<string, unknown>] =>
  syncMovement.mock.calls[0] as unknown as [string, Record<string, unknown>];

describe('Register pay a supplier', () => {
  beforeEach(() => {
    useTillCurrencyStore.setState({
      base: { code: 'USD', minorUnits: 2, rate: '1' },
      currencies: [{ code: 'USD', minorUnits: 2, rate: '1' }],
      drawerCurrency: 'USD',
      refresh: vi.fn(async () => undefined),
    });
    useExpenseCategoryStore.setState({
      categories: [{ id: '31', name: 'Supplies' }],
      refresh: vi.fn(async () => undefined),
    });
    useRegisterSupplierStore.setState({
      suppliers: [
        { id: '1', name: 'Abu Ali Dairy', phone: '03 111 222' },
        { id: '2', name: 'Bekaa Bakery', phone: '' },
      ],
      refresh: refreshSuppliers,
    });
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

  it('is offered under money out', () => {
    render(<RegisterScreen />);
    const out = screen.getByRole('region', { name: 'Money out' });
    expect(within(out).getByRole('button', { name: /^Pay a supplier/ })).toBeTruthy();
  });

  it('reads the suppliers when the screen opens, as the PIN employee', () => {
    render(<RegisterScreen />);
    expect(refreshSuppliers).toHaveBeenCalledWith(4);
  });

  it('pays a picked supplier in cash from the drawer, sending its id and name', async () => {
    openPaySupplier();
    typeSupplier('abu');
    expect(screen.queryByRole('button', { name: /^Bekaa Bakery/ })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /^Abu Ali Dairy/ }));
    expect(screen.getByText('Abu Ali Dairy')).toBeTruthy();
    amount('12.5');
    save();

    await waitFor(() =>
      expect(toastMock.success).toHaveBeenCalledWith(
        'Payment of $12.50 to Abu Ali Dairy saved',
        expect.objectContaining({ action: expect.objectContaining({ label: 'Print slip' }) }),
      )
    );
    expect(sent()[0]).toBe('expense');
    expect(sent()[1]).toMatchObject({
      amount: 12.5,
      supplier_id: '1',
      supplier_name: 'Abu Ali Dairy',
      operator_token: 'signed.employee.token',
    });
    expect(sent()[1].client_entry_id).toEqual(expect.any(String));
    expect(useCashDrawerStore.getState().expectedCash()).toBe(87.5);
    // Ready for the next payment.
    expect((supplierSearch() as HTMLInputElement).value).toBe('');
  });

  it('adds a supplier typed by name, which the server adds once', async () => {
    openPaySupplier();
    typeSupplier('  Hamra Fresh ');
    fireEvent.click(screen.getByRole('button', { name: 'Add “Hamra Fresh”' }));
    amount('20');
    save();

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(sent()[1]).toMatchObject({ supplier_name: 'Hamra Fresh' });
    expect(sent()[1]).not.toHaveProperty('supplier_id');
  });

  it('offers no new supplier when the typed name is already one, letter case ignored', () => {
    openPaySupplier();
    typeSupplier('bekaa bakery');
    expect(screen.getByRole('button', { name: /^Bekaa Bakery/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /^Add/ })).toBeNull();
  });

  it('asks for a supplier before anything is sent, and needs no category', async () => {
    openPaySupplier();
    amount('12');
    save();
    expect(toastMock.error).toHaveBeenCalledWith('Choose a supplier or add one by name.');
    expect(syncMovement).not.toHaveBeenCalled();

    typeSupplier('Bekaa');
    fireEvent.click(screen.getByRole('button', { name: /^Bekaa Bakery/ }));
    save();
    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(sent()[1]).not.toHaveProperty('category_id');
  });

  it('lets the cashier change the picked supplier', () => {
    openPaySupplier();
    typeSupplier('abu');
    fireEvent.click(screen.getByRole('button', { name: /^Abu Ali Dairy/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Change supplier' }));
    expect(supplierSearch()).toBeTruthy();
    expect(screen.queryByText('Abu Ali Dairy')).toBeNull();
  });

  it('sends the receipt, category and note with the payment', async () => {
    openPaySupplier();
    typeSupplier('abu');
    fireEvent.click(screen.getByRole('button', { name: /^Abu Ali Dairy/ }));
    amount('30');
    fireEvent.change(screen.getByLabelText('Category'), { target: { value: '31' } });
    fireEvent.change(screen.getByLabelText('Receipt number'), { target: { value: 'D-77' } });
    fireEvent.change(screen.getByLabelText('Note (optional)'), { target: { value: ' Two crates short ' } });
    save();

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(sent()[1]).toMatchObject({
      category_id: '31',
      reference_number: 'D-77',
      note: 'Two crates short',
      supplier_id: '1',
    });
  });

  it('keeps the payment offline with its supplier and its entry key', async () => {
    syncMovement.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    openPaySupplier();
    typeSupplier('abu');
    fireEvent.click(screen.getByRole('button', { name: /^Abu Ali Dairy/ }));
    amount('15');
    save();

    await waitFor(() => expect(toastMock.warning).toHaveBeenCalled());
    const { queue } = useCashMovementQueueStore.getState();
    expect(queue).toMatchObject([
      {
        action: 'expense',
        payload: { amount: 15, supplier_id: '1', supplier_name: 'Abu Ali Dairy' },
      },
    ]);
    // The queued entry keeps the key the first attempt carried, so a replay is never a second payment.
    expect(queue[0].payload.client_entry_id).toBe(sent()[1].client_entry_id);
    expect(useCashDrawerStore.getState().expectedCash()).toBe(85);
  });

  it('still offers the suppliers it knew when the till is offline', async () => {
    refreshSuppliers.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    openPaySupplier();
    await waitFor(() => expect(refreshSuppliers).toHaveBeenCalled());
    typeSupplier('bek');
    expect(screen.getByRole('button', { name: /^Bekaa Bakery/ })).toBeTruthy();
  });

  it.each([
    ['fr' as const, /^Payer un fournisseur/, 'Fournisseur', /^Ajouter «\sHamra\s»$/],
    ['ar' as const, /^الدفع لمورّد/, 'المورّد', /^إضافة «\u2068Hamra\u2069»$/],
  ])('renders in %s', async (language, tile, label, add) => {
    await switchLanguage(language);
    render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: tile }));
    fireEvent.change(screen.getByLabelText(label), { target: { value: 'Hamra' } });
    expect(screen.getByRole('button', { name: add })).toBeTruthy();
  });
});
