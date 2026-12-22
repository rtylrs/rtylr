/**
 * A double-submitted refund pays the customer twice, so the confirm dialog
 * must be idempotent: disabled while in flight, guarded in the handler, and
 * re-armed after a failure so the cashier can retry.
 */
import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import i18n, { switchLanguage } from '../../test/i18n';
import RefundScreen from './index';

const refundClient = vi.hoisted(() => ({ processRefund: vi.fn() }));
const orderClient = vi.hoisted(() => ({ getOrderDetail: vi.fn() }));
const recordCashRefund = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
const params = vi.hoisted(() => ({ orderId: '7' }));
const flag = vi.hoisted(() => ({ on: false }));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => flag.on,
}));

vi.mock('../../shared/services/reasons/useReasonList', () => ({
  useReasonList: () => ({
    list: { kind: 'refund', reasons: [{ code: 'wrong_item' }, { label: 'Cold coffee' }] },
    loading: false,
    failed: false,
  }),
}));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: (client: { name?: string }) => {
    if (client.name === 'OrderRefundServiceClient') return refundClient;
    if (client.name === 'OrderServiceClient') return orderClient;
    return {};
  },
}));

vi.mock('react-router-dom', () => ({
  useParams: () => params,
  useNavigate: () => navigate,
}));

vi.mock('sonner', () => ({ toast: toastMock }));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

vi.mock('../../shared/components/ManagerRequired', () => ({ default: () => <div /> }));

vi.mock('../../shared/hooks/useCapabilities', () => ({
  useCapabilities: () => ({ canRefund: true }),
}));

vi.mock('../../shared/stores/receiptsStore', () => ({
  useReceiptsStore: (selector: (s: { byOrder: () => undefined }) => unknown) =>
    selector({ byOrder: () => undefined }),
}));

vi.mock('../../shared/stores/cashDrawerStore', () => ({
  useCashDrawerStore: (selector: (s: { recordCashRefund: () => void }) => unknown) =>
    selector({ recordCashRefund }),
}));

async function openConfirmDialog() {
  render(<RefundScreen />);
  fireEvent.click(await screen.findByText('Issue Full Refund'));
  return screen.findByRole('button', { name: 'Refund' });
}

describe('RefundScreen confirm dialog', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    orderClient.getOrderDetail.mockResolvedValue({ order: { total: 50 } });
    refundClient.processRefund.mockResolvedValue(undefined);
  });

  afterEach(() => {
    params.orderId = '7';
    cleanup();
  });

  it.each([
    ['en', 'This order used a gift card and can’t be refunded here. No money was returned.'],
    ['ar', 'لا يمكن استرداد قيمة هذا الطلب هنا لأن الدفع شمل بطاقة هدية. لم يُردّ أي مبلغ.'],
    ['fr', 'Impossible de rembourser cette commande ici, car une carte cadeau a été utilisée. Aucun montant n’a été remboursé.'],
  ] as const)('explains a refused gift refund in %s without paying out', async (lang, message) => {
    await switchLanguage(lang);
    refundClient.processRefund.mockRejectedValueOnce(
      Object.assign(new Error('Request failed with status 409'), {
        statusCode: 409,
        body: JSON.stringify({ message: 'Gift card payments cannot be refunded' }),
      }),
    );
    const { rerender } = render(<RefundScreen />);
    const issue = await screen.findByRole('button', { name: i18n.t('refund.issueFull') });
    fireEvent.click(issue);
    fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.confirm') }));
    expect((await screen.findByRole('alert')).textContent).toBe(message);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(issue).toHaveProperty('disabled', true);
    fireEvent.click(issue);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(refundClient.processRefund).toHaveBeenCalledTimes(1);
    expect(recordCashRefund).not.toHaveBeenCalled();
    expect(toastMock.success).not.toHaveBeenCalled();
    expect(navigate).not.toHaveBeenCalled();

    params.orderId = '8';
    rerender(<RefundScreen />);
    expect(screen.queryByRole('alert')).toBeNull();
    const next = await screen.findByRole('button', { name: i18n.t('refund.issueFull') });
    expect(next).toHaveProperty('disabled', false);
    fireEvent.click(next);
    fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.confirm') }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    expect(refundClient.processRefund).toHaveBeenLastCalledWith(expect.objectContaining({ orderId: '8' }));
  });

  it('sends one refund when confirm is double-clicked', async () => {
    // Never resolves during the test, so the second click lands mid-flight.
    let release: (() => void) | undefined;
    refundClient.processRefund.mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          release = resolve;
        })
    );

    const confirm = await openConfirmDialog();
    fireEvent.click(confirm);
    fireEvent.click(confirm);
    fireEvent.click(confirm);

    expect(refundClient.processRefund).toHaveBeenCalledTimes(1);

    release?.();
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
  });

  it('disables both dialog buttons while the refund is in flight', async () => {
    let release: (() => void) | undefined;
    refundClient.processRefund.mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          release = resolve;
        })
    );

    const confirm = await openConfirmDialog();
    fireEvent.click(confirm);

    await waitFor(() => expect((confirm as HTMLButtonElement).disabled).toBe(true));
    expect((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled).toBe(true);

    release?.();
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
  });

  it('does not dismiss the dialog on an outside click while in flight', async () => {
    let release: (() => void) | undefined;
    refundClient.processRefund.mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          release = resolve;
        })
    );

    const confirm = await openConfirmDialog();
    fireEvent.click(confirm);
    await waitFor(() => expect((confirm as HTMLButtonElement).disabled).toBe(true));

    fireEvent.click(screen.getByRole('dialog'));
    expect(screen.getByRole('dialog')).toBeTruthy();

    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.getByRole('dialog')).toBeTruthy();

    release?.();
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
  });

  it('re-enables confirm after a failure so the cashier can retry', async () => {
    refundClient.processRefund
      .mockRejectedValueOnce(new Error('Network error'))
      .mockResolvedValueOnce(undefined);

    const confirm = await openConfirmDialog();
    fireEvent.click(confirm);

    await waitFor(() => expect(toastMock.error).toHaveBeenCalledWith('Network error'));
    // Dialog stays open and the button is live again.
    expect((confirm as HTMLButtonElement).disabled).toBe(false);
    expect(refundClient.processRefund).toHaveBeenCalledTimes(1);

    fireEvent.click(confirm);

    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(2));
    expect(navigate).toHaveBeenCalledWith('/receipts');
  });

  it('shows Arabic labels but records the reason the server knows', async () => {
    await switchLanguage('ar');
    render(<RefundScreen />);

    const reason = (await screen.findByRole('combobox')) as HTMLSelectElement;
    expect(screen.getByRole('option', { name: 'صنف خاطئ' })).toBeTruthy();
    fireEvent.change(reason, { target: { value: 'Wrong item' } });

    fireEvent.click(screen.getByRole('button', { name: 'إجراء استرداد كامل' }));
    fireEvent.click(await screen.findByRole('button', { name: 'استرداد' }));

    await waitFor(() =>
      expect(refundClient.processRefund).toHaveBeenCalledWith(
        expect.objectContaining({ reason: 'Wrong item' })
      )
    );
    expect(toastMock.success).toHaveBeenCalledWith('تم الاسترداد');
  });
});

describe('RefundScreen reason, with the Register on', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    flag.on = true;
    orderClient.getOrderDetail.mockResolvedValue({ order: { total: 50 } });
    refundClient.processRefund.mockResolvedValue(undefined);
  });

  afterEach(() => {
    cleanup();
    flag.on = false;
  });

  it("sends the owner's reason and the note", async () => {
    render(<RefundScreen />);
    const issue = await screen.findByRole('button', { name: 'Issue Full Refund' });
    expect(issue).toHaveProperty('disabled', true);

    fireEvent.click(screen.getByRole('radio', { name: 'Cold coffee' }));
    fireEvent.change(screen.getByLabelText('Note (optional)'), { target: { value: 'Table 4' } });
    fireEvent.click(issue);
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));

    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(1));
    expect(refundClient.processRefund).toHaveBeenCalledWith({
      orderId: '7',
      amount: 50,
      reason: 'Cold coffee',
      note: 'Table 4',
    });
  });

  it('holds the refund until Other has a note', async () => {
    render(<RefundScreen />);
    const issue = await screen.findByRole('button', { name: 'Issue Full Refund' });
    fireEvent.click(screen.getByRole('radio', { name: 'Other' }));
    expect(issue).toHaveProperty('disabled', true);
    fireEvent.change(screen.getByLabelText('Note (required)'), { target: { value: '   ' } });
    expect(issue).toHaveProperty('disabled', true);
    fireEvent.change(screen.getByLabelText('Note (required)'), { target: { value: 'Card declined twice' } });
    expect(issue).toHaveProperty('disabled', false);
  });
});
