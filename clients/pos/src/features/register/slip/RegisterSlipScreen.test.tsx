import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { syncMovement, send, myLocations, print, toastMock } = vi.hoisted(() => ({
  print: vi.fn(),
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
  syncMovement: vi.fn(async () => undefined),
  send: vi.fn(async () => ({ recorded: true, entryId: '41' })),
  myLocations: vi.fn(async () => ({ locations: [{ id: '4', name: 'Hamra' }] })),
}));

vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../../layouts/ScreenLayout', () => ({
  default: ({ title, children }: { title: string; children: React.ReactNode }) => (
    <div>
      <h1>{title}</h1>
      {children}
    </div>
  ),
}));
vi.mock('../../close-session/sessionCash', () => ({ fetchSessionCash: vi.fn(async () => Promise.reject(new TypeError('Failed to fetch'))) }));
vi.mock('../../close-session/closeSessionWorkflow', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../close-session/closeSessionWorkflow')>()),
  resolveOpenSessionId: vi.fn(async () => 10),
}));
vi.mock('../../../shared/services/reasons/useReasonList', () => ({
  useReasonList: () => ({ list: { kind: 'cash', reasons: [] }, loading: false, failed: false }),
}));
vi.mock('../../cash-drop/cashMovementQueueSync', () => ({ syncCashMovementWithApi: syncMovement }));
vi.mock('../useRegisterTypeSelection', () => ({
  useRegisterTypeSelection: () => ({ enabled: undefined, loading: false }),
}));
vi.mock('@voxire/voxie/pos/register_slip/v1/client', () => ({
  RegisterSlipServiceClient: class {
    recordSlipPrint = send;
  },
}));
vi.mock('@voxire/voxie/pos/access/v1/client', () => ({
  AccessServiceClient: class {
    getMyLocations = myLocations;
  },
}));

import RegisterScreen from '../index';
import RegisterEntryForm from '../RegisterEntryForm';
import { registerType } from '../registerTypes';
import { slipToastId } from './printSlip';
import { useTillCurrencyStore } from '../../../shared/stores/tillCurrencyStore';
import { useCashDrawerStore } from '../../../shared/stores/cashDrawerStore';
import { useExpenseCategoryStore } from '../../../shared/stores/expenseCategoryStore';
import { useRegisterSupplierStore } from '../../../shared/stores/registerSupplierStore';
import { useRegisterSlipStore } from '../../../shared/stores/registerSlipStore';
import { useSettingsStore } from '../../../shared/stores/settingsStore';
import { openTradeDrawer, resetTradeDrawer } from '../../cash-drop/tradeFixture';
import { switchLanguage } from '../../../test/i18n';

describe('Register slip from the Register screen', () => {
  beforeEach(() => {
    useTillCurrencyStore.setState({
      base: { code: 'USD', minorUnits: 2, rate: '1' },
      currencies: [{ code: 'USD', minorUnits: 2, rate: '1' }],
      drawerCurrency: 'USD',
      refresh: vi.fn(async () => undefined),
    });
    useExpenseCategoryStore.setState({ categories: [], refresh: vi.fn(async () => undefined) });
    useRegisterSupplierStore.setState({ suppliers: [], refresh: vi.fn(async () => undefined) });
    useRegisterSlipStore.setState({ places: {}, printed: [], prints: [] });
    useSettingsStore.setState((s) => ({ business: { ...s.business, name: 'Two Shots Coffee' } }));
    resetTradeDrawer();
    openTradeDrawer(10, '7', 4);
    useCashDrawerStore.setState({ sessionId: 10, movements: [], openingFloat: 0, cashReadable: true });
    vi.stubGlobal('print', print);
  });

  afterEach(async () => {
    cleanup();
    resetTradeDrawer();
    vi.unstubAllGlobals();
    vi.clearAllMocks();
    document.querySelectorAll('.register-slip-print').forEach((node) => node.remove());
    await switchLanguage('en');
  });

  it('prints the slip of an entry just made, from what the till holds', async () => {
    render(<RegisterScreen />);
    // A sale in the drawer has no slip.
    useCashDrawerStore.getState().recordCashSale(12, 'order-1');

    fireEvent.click(screen.getByRole('button', { name: /Top up from safe/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '50' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    const clientEntryId = (syncMovement.mock.calls[0] as unknown[])[1] as { client_entry_id: string };

    const recent = screen.getByRole('region', { name: 'This drawer' });
    const buttons = await within(recent).findAllByRole('button', { name: /Print slip/ });
    expect(buttons).toHaveLength(1);
    await waitFor(() => expect(useRegisterSlipStore.getState().places).toEqual({ 4: 'Hamra' }));

    fireEvent.click(buttons[0]);
    const sheet = screen.getByRole('dialog', { name: 'Register slip' });
    const slip = within(within(sheet).getByRole('article', { name: 'Register slip' }));
    expect(slip.getByText('Two Shots Coffee')).toBeTruthy();
    expect(slip.getByText('Hamra')).toBeTruthy();
    expect(slip.getByText('Top up from safe')).toBeTruthy();
    expect(slip.getByText('$50.00')).toBeTruthy();
    expect(slip.getByText('Sara')).toBeTruthy();
    expect(slip.getByText(clientEntryId.client_entry_id)).toBeTruthy();

    fireEvent.click(within(sheet).getByRole('button', { name: 'Print' }));
    expect(print).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(send).toHaveBeenCalledTimes(1));
    expect(send).toHaveBeenCalledWith(
      expect.objectContaining({ branchId: '4', clientEntryId: clientEntryId.client_entry_id }),
      expect.anything()
    );

    fireEvent.click(within(sheet).getByRole('button', { name: 'Close' }));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('offers the slip from the message that confirms the entry', async () => {
    render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: /Top up from safe/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '50' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(toastMock.success).toHaveBeenCalledTimes(1));
    const clientEntryId = (syncMovement.mock.calls[0] as unknown[])[1] as { client_entry_id: string };
    const [, options] = toastMock.success.mock.calls[0] as [
      string,
      { id: string; action: { label: string; onClick: () => void }; duration: number },
    ];
    expect(options.action.label).toBe('Print slip');
    expect(options.duration).toBe(10_000);
    expect(options.id).toBe(slipToastId(clientEntryId.client_entry_id));

    // The location name may load after the save; the slip is built at the click.
    await waitFor(() => expect(useRegisterSlipStore.getState().places).toEqual({ 4: 'Hamra' }));
    act(() => options.action.onClick());
    const sheet = screen.getByRole('dialog', { name: 'Register slip' });
    const slip = within(within(sheet).getByRole('article', { name: 'Register slip' }));
    expect(slip.getByText('Hamra')).toBeTruthy();
    expect(slip.getByText('Top up from safe')).toBeTruthy();
    expect(slip.getByText('$50.00')).toBeTruthy();
    expect(slip.getByText(clientEntryId.client_entry_id)).toBeTruthy();
  });

  it('closes the message offering the slip when the cashier leaves the Register', async () => {
    const { unmount } = render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: /Top up from safe/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '50' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(toastMock.success).toHaveBeenCalledTimes(1));
    const clientEntryId = (syncMovement.mock.calls[0] as unknown[])[1] as { client_entry_id: string };
    const [, options] = toastMock.success.mock.calls[0] as [string, { action: { onClick: () => void } }];

    unmount();
    expect(toastMock.dismiss).toHaveBeenCalledWith(slipToastId(clientEntryId.client_entry_id));
    // A click that still lands opens nothing and throws nothing.
    expect(() => options.action.onClick()).not.toThrow();
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('takes the offer back once the entry is undone', async () => {
    render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: /Top up from safe/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '50' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(toastMock.success).toHaveBeenCalledTimes(1));
    const { client_entry_id } = (syncMovement.mock.calls[0] as unknown[])[1] as { client_entry_id: string };
    const [, options] = toastMock.success.mock.calls[0] as [string, { action: { onClick: () => void } }];
    expect(toastMock.dismiss).not.toHaveBeenCalled();

    act(() => useCashDrawerStore.getState().markUndone({ client_entry_id }, 'undo-00001'));
    expect(toastMock.dismiss).toHaveBeenCalledWith(slipToastId(client_entry_id));
    // A click that lands while the message is closing opens nothing.
    act(() => options.action.onClick());
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('keeps a saved entry saved when its slip cannot be built', async () => {
    const topUp = registerType('top_up');
    render(
      <RegisterEntryForm
        type={{ ...topUp, action: topUp.action! }}
        currencies={[{ code: 'USD', minorUnits: 2, rate: '1' }]}
        drawerCurrency="USD"
        takesNotes
        slipFor={() => {
          throw new Error('slip broke');
        }}
      />
    );
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '50' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(toastMock.success).toHaveBeenCalledTimes(1));
    expect(toastMock.success).toHaveBeenCalledWith(expect.stringContaining('Top-up of'), undefined);
    expect(toastMock.error).not.toHaveBeenCalled();
    expect(syncMovement).toHaveBeenCalledTimes(1);
    expect(useCashDrawerStore.getState().movements).toHaveLength(1);
    // The form is cleared for the next entry, as after any save.
    expect((screen.getByLabelText('Amount') as HTMLInputElement).value).toBe('');
  });

  it('offers the slip in Arabic, right to left', async () => {
    await switchLanguage('ar');
    useCashDrawerStore.getState().paidOut(20, '', undefined, {
      clientEntryId: 'entry-ar-0001',
      kind: 'expense',
      method: 'cash',
      occurredAt: '2026-12-20T09:00:00.000Z',
    });
    render(<RegisterScreen />);

    fireEvent.click(screen.getByRole('button', { name: /طباعة القسيمة/ }));
    const sheet = screen.getByRole('dialog', { name: 'قسيمة الصندوق' });
    expect(within(sheet).getByRole('article').getAttribute('dir')).toBe('rtl');
    expect(within(sheet).getByText('مصروف')).toBeTruthy();
  });
});
