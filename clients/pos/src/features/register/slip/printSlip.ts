import { createElement } from 'react';
import { flushSync } from 'react-dom';
import { createRoot, type Root } from 'react-dom/client';
import { I18nextProvider, type useTranslation } from 'react-i18next';
import { resolveTenantBusinessId } from '@voxire/api';
import type { CashMovement } from '../../../shared/stores/cashDrawerStore';
import { useEmployeeSessionStore } from '../../../shared/stores/employeeSessionStore';
import { useRegisterSlipStore } from '../../../shared/stores/registerSlipStore';
import RegisterSlip, { type RegisterSlipData } from './RegisterSlip';
import { syncPendingSlipPrints } from './slipPrintQueue';

/** What the till knows about itself when a slip prints. */
export interface SlipTill {
  businessName?: string;
  locationName?: string;
  /** The drawer's own currency, for an entry made in it. */
  drawerCurrency: string | null;
}

/** The slip of a Register entry listed on the Register, or null for a line that has none. */
/** The id of the message that offers an entry's slip, so the screen can close it. */
export function slipToastId(clientEntryId: string): string {
  return `register-slip:${clientEntryId}`;
}

export function slipFromMovement(movement: CashMovement, till: SlipTill): RegisterSlipData | null {
  const entry = movement.entry;
  if (!entry?.clientEntryId) return null;
  return {
    clientEntryId: entry.clientEntryId,
    kind: entry.kind,
    amount: movement.amount,
    currency: entry.currency ?? movement.currency ?? till.drawerCurrency,
    method: entry.method,
    supplierName: entry.supplierName,
    referenceNumber: entry.referenceNumber,
    receiptName: entry.receiptName,
    description: entry.description,
    cashierName: entry.cashierName ?? movement.employeeName,
    occurredAt: entry.occurredAt || movement.at,
    businessName: till.businessName,
    locationName: till.locationName,
  };
}

const ROOT_CLASS = 'register-slip-print';
const PRINTING_CLASS = 'printing-register-slip';
let mounted: { root: Root; host: HTMLElement } | null = null;

function clear(): void {
  document.documentElement.classList.remove(PRINTING_CLASS);
  if (!mounted) return;
  mounted.root.unmount();
  mounted.host.remove();
  mounted = null;
}

/** The translations of the screen that prints, so the slip reads in its language. */
export type SlipI18n = ReturnType<typeof useTranslation>['i18n'];

export interface PrintSlipDeps {
  /** The browser's print, which the till's webview sends to its printer. */
  print: () => void;
}

const defaultDeps: PrintSlipDeps = { print: () => window.print() };

/**
 * Prints one entry's slip through the browser print, from what the till
 * holds: it needs no connection. Only the slip is printed; the screen is
 * hidden from the page while it does. The first print of an entry is noted
 * for the History; a reprint is not.
 */
export function printRegisterSlip(
  slip: RegisterSlipData,
  locationId: number,
  i18n: SlipI18n,
  deps: PrintSlipDeps = defaultDeps
): void {
  clear();
  const host = document.createElement('div');
  host.className = ROOT_CLASS;
  document.body.appendChild(host);
  const root = createRoot(host);
  mounted = { root, host };
  flushSync(() =>
    root.render(createElement(I18nextProvider, { i18n }, createElement(RegisterSlip, { slip })))
  );
  document.documentElement.classList.add(PRINTING_CLASS);
  window.addEventListener('afterprint', clear, { once: true });
  // The print dialog can hold window.print() open: the time and PIN sign-in
  // are the ones of the moment Print was pressed.
  const pressed = pressedNow();
  try {
    deps.print();
  } catch (error) {
    window.removeEventListener('afterprint', clear);
    clear();
    throw error;
  }
  noteFirstPrint(slip, locationId, pressed);
}

/** When Print was pressed, and under which PIN sign-in. */
export interface PrintPressed {
  printedAt: string;
  operatorToken: string | null;
}

const pressedNow = (): PrintPressed => ({
  printedAt: new Date().toISOString(),
  operatorToken: useEmployeeSessionStore.getState().employee?.operatorToken ?? null,
});

/** Queues the History line of an entry's first print and tries to send it now. */
export function noteFirstPrint(
  slip: RegisterSlipData,
  locationId: number,
  pressed: PrintPressed = pressedNow()
): boolean {
  const businessId = resolveTenantBusinessId();
  if (!businessId || locationId <= 0) return false;
  const first = useRegisterSlipStore.getState().notePrint({
    clientEntryId: slip.clientEntryId,
    businessId,
    branchId: locationId,
    ...pressed,
  });
  if (first) void syncPendingSlipPrints().catch(() => undefined);
  return first;
}
