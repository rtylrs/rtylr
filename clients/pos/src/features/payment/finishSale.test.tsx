/** The real printer and drawer code. Only the native commands are made up. */
import { act, cleanup, render, renderHook, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn() } }));
vi.mock('../../layouts/POSLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

import { useReceiptsStore } from '../../shared/stores/receiptsStore';
import { useSettingsStore, type PrinterSettings } from '../../shared/stores/settingsStore';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import i18n from '../../test/i18n';
import Receipt from '../receipts/Receipt';
import { finishSale, PRINT_TURN_MS, useReceiptPrinting } from './finishSale';

const names = () => invoke.mock.calls.map(([name]) => name);

function finish(printer: Partial<PrinterSettings>) {
  return finishSale({
    scope: openTradeDrawer(),
    print: {
      printer: { ...useSettingsStore.getState().printer, name: 'Front', cashDrawerKick: true, ...printer },
      items: [],
      subtotal: 5,
      taxAmount: 0,
      discountAmount: 0,
      tipAmount: 0,
      total: 5,
      paymentMethod: 'Cash',
      amountPaid: 5,
      changeDue: 0,
      orderNumber: '42',
      businessName: 'Test Cafe',
      kickDrawer: true,
    },
  }, i18n.t);
}

beforeEach(() => {
  invoke.mockReset();
  invoke.mockResolvedValue('ok');
  resetTradeDrawer();
});
afterEach(() => {
  vi.useRealTimers();
  cleanup();
  resetTradeDrawer();
});

it('sends one receipt and one drawer command to a Windows printer', async () => {
  await finish({ transport: 'windows' });
  expect(names().sort()).toEqual(['open_cash_drawer', 'print_receipt']);
  const [, sent] = invoke.mock.calls.find(([name]) => name === 'print_receipt') ?? [];
  expect(sent.receipt.open_drawer).toBe(false);
});

it('sends the drawer inside the one receipt to a network printer', async () => {
  await finish({ transport: 'network', networkHost: '10.0.0.9', networkPort: 9100 });
  expect(names()).toEqual(['print_receipt']);
  expect(invoke.mock.calls[0][1].receipt.open_drawer).toBe(true);
});

it('keeps Print closed, with the reason, until the receipt has printed by itself', async () => {
  let answer: (value: string) => void = () => undefined;
  invoke.mockImplementation((name: string) =>
    name === 'print_receipt' ? new Promise((resolve) => (answer = resolve)) : Promise.resolve('ok')
  );
  useReceiptsStore.setState({
    receipts: [{ id: '1', orderId: '42', items: [], total: 5, payments: [], printedAt: '2026-12-30T08:00:00Z' }],
  } as never);
  render(
    <MemoryRouter>
      <Receipt />
    </MemoryRouter>
  );
  const button = () => screen.getByRole<HTMLButtonElement>('button', { name: 'Print' });
  expect(button().disabled).toBe(false);

  let finished: Promise<void> = Promise.resolve();
  await act(async () => {
    finished = finish({ transport: 'windows' });
  });
  expect(button().disabled).toBe(true);
  expect(screen.getByText('The receipt is still printing. You can print a copy afterwards.')).toBeTruthy();
  await act(async () => {
    answer('ok');
    await finished;
  });
  expect(button().disabled).toBe(false);
  expect(names().filter((name) => name === 'print_receipt')).toHaveLength(1);
});

it('gives the button back in the end when the printer never answers', async () => {
  invoke.mockImplementation((name: string) =>
    name === 'print_receipt' ? new Promise(() => undefined) : Promise.resolve('ok')
  );
  const { result } = renderHook(() => useReceiptPrinting());
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  await act(async () => {
    void finish({ transport: 'windows' });
  });
  await act(() => vi.advanceTimersByTimeAsync(PRINT_TURN_MS - 1));
  expect(result.current).toBe(true);
  await act(() => vi.advanceTimersByTimeAsync(1));
  expect(result.current).toBe(false);
});
