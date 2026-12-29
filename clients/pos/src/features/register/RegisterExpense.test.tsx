import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { toastMock, syncMovement, keepReceiptPhoto, forgetReceiptPhoto, tenant } = vi.hoisted(() => ({
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
  syncMovement: vi.fn(async () => undefined),
  keepReceiptPhoto: vi.fn(async () => undefined),
  forgetReceiptPhoto: vi.fn(async () => undefined),
  tenant: { businessId: '101' as string | null },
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
vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  resolveTenantBusinessId: () => tenant.businessId,
}));

import RegisterScreen from './index';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import { useExpenseCategoryStore } from '../../shared/stores/expenseCategoryStore';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { switchLanguage } from '../../test/i18n';

const refreshCategories = vi.fn(async () => undefined);

function openExpense(): void {
  render(<RegisterScreen />);
  fireEvent.click(screen.getByRole('button', { name: /^Expense/ }));
  fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '12.5' } });
}

const save = (): void => {
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
};

const sent = (): [string, Record<string, unknown>] =>
  syncMovement.mock.calls[0] as unknown as [string, Record<string, unknown>];

describe('Register expense', () => {
  beforeEach(() => {
    tenant.businessId = '101';
    useTillCurrencyStore.setState({
      base: { code: 'USD', minorUnits: 2, rate: '1' },
      currencies: [{ code: 'USD', minorUnits: 2, rate: '1' }],
      drawerCurrency: 'USD',
      refresh: vi.fn(async () => undefined),
    });
    useExpenseCategoryStore.setState({
      categories: [
        { id: '31', name: 'Cleaning' },
        { id: '32', name: 'Transport' },
      ],
      refresh: refreshCategories,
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

  it('records the expense under its category and takes it from the drawer', async () => {
    openExpense();
    fireEvent.change(screen.getByLabelText('Category'), { target: { value: '31' } });
    fireEvent.change(screen.getByLabelText('What it was for'), { target: { value: ' Floor soap ' } });
    save();

    await waitFor(() => expect(toastMock.success).toHaveBeenCalledWith('Expense of $12.50 saved', expect.objectContaining({ action: expect.objectContaining({ label: 'Print slip' }) })));
    expect(sent()[0]).toBe('expense');
    expect(sent()[1]).toMatchObject({
      amount: 12.5,
      category_id: '31',
      description: 'Floor soap',
      operator_token: 'signed.employee.token',
    });
    expect(useCashDrawerStore.getState().expectedCash()).toBe(87.5);
    expect((screen.getByLabelText('Category') as HTMLSelectElement).value).toBe('');
  });

  it('is named after its category in the History when the cashier says nothing more', async () => {
    openExpense();
    fireEvent.change(screen.getByLabelText('Category'), { target: { value: '31' } });
    save();

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(sent()[1]).toMatchObject({ category_id: '31', description: 'Cleaning' });
  });

  it('reads the categories when the screen opens, before any form', () => {
    render(<RegisterScreen />);
    expect(refreshCategories).toHaveBeenCalledWith(4);
  });

  it('asks what it was for when neither a category nor a description says', () => {
    openExpense();
    save();
    expect(toastMock.error).toHaveBeenCalledWith('Choose a category or say what it was for.');
    expect(syncMovement).not.toHaveBeenCalled();
  });

  it('takes a description alone, and a business with no categories is not asked for one', async () => {
    useExpenseCategoryStore.setState({ categories: [] });
    openExpense();
    expect(screen.queryByLabelText('Category')).toBeNull();
    save();
    expect(toastMock.error).toHaveBeenCalledWith('Say what it was for.');

    fireEvent.change(screen.getByLabelText('What it was for'), { target: { value: 'Ice' } });
    save();
    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(sent()[1]).toMatchObject({ description: 'Ice' });
    expect(sent()[1]).not.toHaveProperty('category_id');
  });

  it('keeps the expense and its category for later when the till is offline', async () => {
    syncMovement.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    openExpense();
    fireEvent.change(screen.getByLabelText('Category'), { target: { value: '32' } });
    save();

    await waitFor(() => expect(toastMock.warning).toHaveBeenCalled());
    expect(useCashMovementQueueStore.getState().queue).toMatchObject([
      { action: 'expense', payload: { category_id: '32', description: 'Transport', amount: 12.5 } },
    ]);
  });

  it('asks for no category on any other payout, and for no listed reason on an expense', () => {
    render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: /^Other payout/ }));
    expect(screen.queryByLabelText('Category')).toBeNull();
    expect(screen.getByRole('group', { name: 'Reason' })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /^Expense/ }));
    expect(screen.queryByRole('group', { name: 'Reason' })).toBeNull();
    expect(screen.queryByRole('radio')).toBeNull();
  });

  it.each([
    ['fr' as const, /^Dépense/, 'Catégorie'],
    ['ar' as const, /^مصروف/, 'الفئة'],
  ])('renders in %s', async (language, button, category) => {
    await switchLanguage(language);
    render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: button }));
    expect(screen.getByLabelText(category)).toBeTruthy();
  });
});
