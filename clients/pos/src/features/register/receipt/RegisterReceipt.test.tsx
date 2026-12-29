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
vi.mock('../../cash-drop/cashMovementQueueSync', () => ({ syncCashMovementWithApi: syncMovement }));
// The business never chose, so the till offers every type it knows.
vi.mock('../useRegisterTypeSelection', () => ({
  useRegisterTypeSelection: () => ({ enabled: undefined, loading: false }),
}));
vi.mock('../../../shared/services/reasons/useReasonList', () => ({
  useReasonList: () => ({
    list: { kind: 'cash', reasons: [{ code: 'small_purchase' }, { label: 'Bank run' }] },
    loading: false,
    failed: false,
  }),
}));
vi.mock('./receiptPhotoQueue', () => ({ keepReceiptPhoto, forgetReceiptPhoto }));
vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  resolveTenantBusinessId: () => tenant.businessId,
}));

import RegisterScreen from '../index';
import { useTillCurrencyStore } from '../../../shared/stores/tillCurrencyStore';
import { openTradeDrawer, resetTradeDrawer } from '../../cash-drop/tradeFixture';
import { useExpenseCategoryStore } from '../../../shared/stores/expenseCategoryStore';
import { useCashDrawerStore } from '../../../shared/stores/cashDrawerStore';

function openPaidOut(): void {
  render(<RegisterScreen />);
  fireEvent.click(screen.getByRole('button', { name: /^Other payout/ }));
  fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '12' } });
  fireEvent.click(screen.getByRole('radio', { name: 'Small purchase' }));
}

function pickPhoto(file: File): void {
  fireEvent.change(screen.getByTestId('register-receipt-photo'), { target: { files: [file] } });
}

describe('Register receipt step', () => {
  beforeEach(() => {
    tenant.businessId = '101';
    useTillCurrencyStore.setState({
      base: { code: 'USD', minorUnits: 2, rate: '1' },
      currencies: [{ code: 'USD', minorUnits: 2, rate: '1' }],
      drawerCurrency: 'USD',
      refresh: vi.fn(async () => undefined),
    });
    useExpenseCategoryStore.setState({ categories: [], refresh: vi.fn(async () => undefined) });
    resetTradeDrawer();
    openTradeDrawer(10, '7', 4);
    useCashDrawerStore.setState({ sessionId: 10, movements: [], openingFloat: 0 });
    URL.createObjectURL = vi.fn(() => 'blob:receipt');
    URL.revokeObjectURL = vi.fn();
  });

  afterEach(() => {
    cleanup();
    resetTradeDrawer();
    vi.clearAllMocks();
  });

  it('keeps the photo under the same client entry id the entry is sent with', async () => {
    openPaidOut();
    const photo = new File(['jpeg'], 'receipt.jpg', { type: 'image/jpeg' });
    pickPhoto(photo);
    fireEvent.change(screen.getByLabelText('Receipt number'), { target: { value: ' INV-881 ' } });
    fireEvent.change(screen.getByLabelText('Issued by'), { target: { value: 'Hamra Hardware' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    const payload = (syncMovement.mock.calls[0] as unknown[])[1] as Record<string, unknown>;
    expect(payload).toMatchObject({ reference_number: 'INV-881', receipt_name: 'Hamra Hardware' });
    expect(keepReceiptPhoto).toHaveBeenCalledWith({
      clientEntryId: payload.client_entry_id,
      businessId: '101',
      branchId: 4,
      photo,
    });
    expect(forgetReceiptPhoto).not.toHaveBeenCalled();
  });

  it('forgets the kept photo when the entry is refused', async () => {
    syncMovement.mockRejectedValueOnce(Object.assign(new Error('refused'), { statusCode: 400 }));
    openPaidOut();
    pickPhoto(new File(['jpeg'], 'receipt.jpg', { type: 'image/jpeg' }));
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
    const kept = (keepReceiptPhoto.mock.calls[0] as unknown[])[0] as { clientEntryId: string };
    expect(forgetReceiptPhoto).toHaveBeenCalledWith(kept.clientEntryId);
  });

  it('keeps the photo when the entry is queued offline', async () => {
    syncMovement.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    openPaidOut();
    pickPhoto(new File(['jpeg'], 'receipt.jpg', { type: 'image/jpeg' }));
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(toastMock.warning).toHaveBeenCalled());
    expect(toastMock.warning).toHaveBeenCalledWith(
      expect.stringContaining('Kept offline with its photo'),
      expect.objectContaining({ action: expect.objectContaining({ label: 'Print slip' }) }),
    );
    expect(keepReceiptPhoto).toHaveBeenCalledTimes(1);
    expect(forgetReceiptPhoto).not.toHaveBeenCalled();
  });

  it('does not record the entry when it cannot tell which business the photo belongs to', async () => {
    tenant.businessId = null;
    openPaidOut();
    pickPhoto(new File(['jpeg'], 'receipt.jpg', { type: 'image/jpeg' }));
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
    expect(keepReceiptPhoto).not.toHaveBeenCalled();
    expect(syncMovement).not.toHaveBeenCalled();
  });

  it('refuses a file that is not an image and keeps nothing', async () => {
    openPaidOut();
    pickPhoto(new File(['%PDF'], 'receipt.pdf', { type: 'application/pdf' }));

    expect(toastMock.error).toHaveBeenCalledWith('Choose a photo (an image file).');
    expect(screen.queryByAltText('Receipt photo')).toBeNull();
  });

  it('refuses a photo larger than 10 MB', () => {
    openPaidOut();
    const big = new File(['x'], 'big.jpg', { type: 'image/jpeg' });
    Object.defineProperty(big, 'size', { value: 10 * 1024 * 1024 + 1 });
    pickPhoto(big);

    expect(toastMock.error).toHaveBeenCalledWith('This photo is larger than 10 MB. Choose a smaller one.');
  });

  it('asks for no receipt on a drop to the safe', () => {
    render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: /Drop to safe/ }));
    expect(screen.queryByTestId('register-receipt-photo')).toBeNull();
  });
});
