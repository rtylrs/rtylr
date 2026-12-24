import React from 'react';
import { cleanup, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import RegisterSlip from './RegisterSlip';
import { printRegisterSlip, slipFromMovement } from './printSlip';
import i18n, { switchLanguage } from '../../../test/i18n';
import type { CashMovement } from '../../../shared/stores/cashDrawerStore';
import { useRegisterSlipStore } from '../../../shared/stores/registerSlipStore';
import { useCashMovementQueueStore } from '../../../shared/stores/cashMovementQueueStore';
import { setTestBusinessToken, clearTestBusinessToken } from '../../../test/tokenHelper';
import { useEmployeeSessionStore, type Employee } from '../../../shared/stores/employeeSessionStore';

const send = vi.hoisted(() => vi.fn(async () => ({ recorded: true, entryId: '41' })));
vi.mock('@voxire/voxie/pos/register_slip/v1/client', () => ({
  RegisterSlipServiceClient: class {
    recordSlipPrint = send;
  },
}));

/** A supplier paid in cash, as the till keeps it in its drawer after the entry. */
const paid: CashMovement = {
  id: 'mv_1',
  type: 'paid_out',
  amount: 45,
  at: '2026-12-20T09:00:00.000Z',
  entry: {
    clientEntryId: '6f1c2a8e-entry-0001',
    kind: 'supplier_payment',
    method: 'cash',
    supplierName: 'Grain Mill',
    referenceNumber: 'INV-778',
    receiptName: 'Grain Mill SARL',
    description: 'Flour delivery',
    cashierName: 'Sara',
    occurredAt: '2026-12-20T09:00:00.000Z',
  },
};
const till = { businessName: 'Two Shots Coffee', locationName: 'Hamra', drawerCurrency: 'USD' };

function slip() {
  const built = slipFromMovement(paid, till);
  if (!built) throw new Error('no slip');
  return built;
}

describe('RegisterSlip', () => {
  let fetchSpy: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    fetchSpy = vi.fn(async () => new Response('{}'));
    vi.stubGlobal('fetch', fetchSpy);
    setTestBusinessToken(101);
    useRegisterSlipStore.setState({ places: {}, printed: [], prints: [] });
    useCashMovementQueueStore.setState({ queue: [] });
  });

  afterEach(async () => {
    cleanup();
    vi.unstubAllGlobals();
    vi.clearAllMocks();
    clearTestBusinessToken();
    document.querySelectorAll('.register-slip-print').forEach((node) => node.remove());
    await switchLanguage('en');
  });

  it('renders every field of a local entry and asks nothing of the network', () => {
    render(<RegisterSlip slip={slip()} />);
    const view = within(screen.getByRole('article', { name: 'Register slip' }));
    const value = (label: string) =>
      view.getByText(label, { selector: 'dt' }).nextElementSibling?.textContent;

    expect(view.getByText('Two Shots Coffee')).toBeTruthy();
    expect(view.getByText('Hamra')).toBeTruthy();
    expect(value('Type')).toBe('Pay a supplier');
    expect(value('Amount')).toBe('$45.00');
    expect(value('Method')).toBe('Cash');
    expect(value('Supplier')).toBe('Grain Mill');
    expect(value('Reference')).toBe('INV-778');
    expect(value('Issued by')).toBe('Grain Mill SARL');
    expect(value('For')).toBe('Flour delivery');
    expect(value('Cashier')).toBe('Sara');
    expect(value('Time')).toBeTruthy();
    expect(value('Entry no.')).toBe('6f1c2a8e-entry-0001');
    expect(view.getByText('Cashier signature')).toBeTruthy();
    expect(view.getByText('Received by: name and signature')).toBeTruthy();
    // No bill or purchase order on this entry, so neither line prints.
    expect(view.queryByText('Bill no.')).toBeNull();
    expect(view.queryByText('PO no.')).toBeNull();
    expect(fetchSpy).not.toHaveBeenCalled();
  });

  it('prints a bill and purchase order number when the entry has them', () => {
    render(<RegisterSlip slip={{ ...slip(), billNumber: 'B-12', purchaseOrderNumber: 'PO-9' }} />);
    expect(screen.getByText('Bill no.').nextElementSibling?.textContent).toBe('B-12');
    expect(screen.getByText('PO no.').nextElementSibling?.textContent).toBe('PO-9');
  });

  it('reads right to left in Arabic, with the amount and entry number left to right', async () => {
    await switchLanguage('ar');
    render(<RegisterSlip slip={slip()} />);
    const article = screen.getByRole('article', { name: 'قسيمة الصندوق' });

    expect(article.getAttribute('dir')).toBe('rtl');
    expect(within(article).getByText('الدفع لمورّد')).toBeTruthy();
    expect(within(article).getByText('توقيع أمين الصندوق')).toBeTruthy();
    expect(within(article).getByText('المستلم: الاسم والتوقيع')).toBeTruthy();
    expect(within(article).getByText('$45.00').getAttribute('dir')).toBe('ltr');
    expect(within(article).getByText('6f1c2a8e-entry-0001').getAttribute('dir')).toBe('ltr');
  });

  it('gives no slip for a sale or an entry made before slips', () => {
    expect(slipFromMovement({ id: 's', type: 'sale', amount: 5, at: paid.at }, till)).toBeNull();
    expect(slipFromMovement({ ...paid, entry: undefined }, till)).toBeNull();
  });

  it('prints only the slip, then notes the first print for the History and never a reprint', async () => {
    useEmployeeSessionStore.setState((s) => ({
      employee: s.employee && { ...s.employee, operatorToken: 'pin.token' },
    }));
    let seen: { slip: string | null | undefined; printing: boolean } | null = null;
    const print = vi.fn(() => {
      seen = {
        slip: document.querySelector('.register-slip-print [aria-label="Register slip"]')?.textContent,
        printing: document.documentElement.classList.contains('printing-register-slip'),
      };
    });

    printRegisterSlip(slip(), 4, i18n, { print });

    expect(print).toHaveBeenCalledTimes(1);
    expect(seen).toMatchObject({ printing: true });
    expect(seen!.slip).toContain('Grain Mill');
    expect(useRegisterSlipStore.getState().prints).toEqual([
      expect.objectContaining({ clientEntryId: '6f1c2a8e-entry-0001', businessId: '101', branchId: 4 }),
    ]);
    await vi.waitFor(() => expect(send).toHaveBeenCalledTimes(1));
    expect(send).toHaveBeenCalledWith(
      expect.objectContaining({ branchId: '4', clientEntryId: '6f1c2a8e-entry-0001' }),
      { headers: { 'X-Business-Id': '101' } }
    );

    window.dispatchEvent(new Event('afterprint'));
    expect(document.querySelector('.register-slip-print')).toBeNull();
    expect(document.documentElement.classList.contains('printing-register-slip')).toBe(false);

    printRegisterSlip(slip(), 4, i18n, { print });
    expect(print).toHaveBeenCalledTimes(2);
    expect(useRegisterSlipStore.getState().printed).toEqual(['6f1c2a8e-entry-0001']);
    await vi.waitFor(() => expect(useRegisterSlipStore.getState().prints).toEqual([]));
    expect(send).toHaveBeenCalledTimes(1);
  });

  it('keeps the moment Print was pressed while the print dialog stays open', async () => {
    const cashier: Employee = {
      id: '7',
      posUserId: '7',
      locationId: 4,
      name: 'Sara',
      role: 'cashier',
      capabilities: { canVoid: false, canRefund: false, canOpenDrawer: true, canApplyDiscount: false, maxDiscountPct: 0 },
      operatorToken: 'pin.pressed',
    };
    useEmployeeSessionStore.setState({ employee: cashier });
    const pressedAt = new Date('2026-12-20T09:05:00.000Z');
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(pressedAt);
    const print = vi.fn(() => {
      // The dialog is left open for ten minutes, and the PIN sign-in changes meanwhile.
      vi.setSystemTime(new Date(pressedAt.getTime() + 10 * 60_000));
      useEmployeeSessionStore.setState({ employee: { ...cashier, operatorToken: 'pin.later' } });
    });

    try {
      printRegisterSlip(slip(), 4, i18n, { print });
    } finally {
      vi.useRealTimers();
      useEmployeeSessionStore.setState({ employee: null });
    }

    expect(useRegisterSlipStore.getState().prints).toEqual([
      expect.objectContaining({ printedAt: pressedAt.toISOString(), operatorToken: 'pin.pressed' }),
    ]);
    await vi.waitFor(() => expect(send).toHaveBeenCalledTimes(1));
  });

  it('notes nothing when the print fails, and takes the slip off the page', () => {
    const print = vi.fn(() => {
      throw new Error('no printer');
    });

    expect(() => printRegisterSlip(slip(), 4, i18n, { print })).toThrow('no printer');

    expect(useRegisterSlipStore.getState()).toMatchObject({ printed: [], prints: [] });
    expect(document.querySelector('.register-slip-print')).toBeNull();
    expect(document.documentElement.classList.contains('printing-register-slip')).toBe(false);
    expect(send).not.toHaveBeenCalled();
  });
});
