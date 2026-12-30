import { resolveTenantBusinessId } from '@voxire/api';
import { useSyncExternalStore } from 'react';
import { toast } from 'sonner';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useUserStore } from '../../shared/stores/userStore';
import { canUseNativeHardware } from '../../shared/utils/platform';
import { subscribeCloseIdentity, type CloseScope } from '../close-session/closeIdentity';
import { hasUnresolvedClose } from '../close-session/closeSessionWorkflow';
import { earnPointsAfterPayment } from '../loyalty/loyaltyWorkflow';
import { openCounterTicket } from '../rennili/counterTicket';
import { drawerHasOwnCommand, openDrawer, printReceiptAndOpenDrawer, type PrintOutcome, type PrintReceiptParams } from './paymentHardware';

/** Never hold the receipt for long: a slow ticket prints without the QR. */
const TICKET_WAIT_MS = 2500;

/**
 * The next receipt waits this long for the one before. It is longer than a
 * printer that is off needs to give up on the receipt and the drawer. A printer that never answers must not hold every later receipt.
 */
export const PRINT_TURN_MS = 20_000;

/** A printer that works takes the receipt well within this time. */
export const NO_ANSWER_MS = 3000;

export interface PaidSale {
  /** The register and the person that took the payment. */
  scope: CloseScope;
  /** The sale as it was paid. The cart may hold the next one by now. */
  print: Omit<PrintReceiptParams, 'renniliUrl'>;
  ticketOrderId?: string;
  points?: { customerId: number | null; orderId: number; totalAmount: number };
}

/** Handed over by the screen: outside of one the app has no texts. */
type Translate = (key: string, options: Record<string, string | number>) => string;

const settleWithin = <T>(promise: Promise<T>, ms: number): Promise<T | null> => {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<null>((resolve) => {
    timer = setTimeout(() => resolve(null), ms);
  });
  return Promise.race([promise, timeout]).finally(() => clearTimeout(timer));
};

/**
 * The register was closed or somebody else is at the till. A till that locked
 * itself is neither: nobody else has signed in, and the receipt is still owed.
 */
function handedOver({ sessionId, accountId, businessId, userId }: CloseScope): boolean {
  const { status, activeSession } = useRegisterSessionStore.getState();
  const { employee } = useEmployeeSessionStore.getState();
  return (
    status === 'none' ||
    (activeSession !== null && activeSession.id !== sessionId) ||
    hasUnresolvedClose(sessionId) ||
    useUserStore.getState().userId !== accountId ||
    resolveTenantBusinessId() !== businessId ||
    (employee !== null && employee.id !== userId)
  );
}

// One printer, one sale at a time, in the order they were paid.
let printing: Promise<void> = Promise.resolve();
/** Since when the printer owes an answer. */
let askedAt: number | null = null;

// Receipts that are still on their way to the printer.
let onTheirWay = 0;
const listeners = new Set<() => void>();
function count(change: 1 | -1) {
  onTheirWay += change;
  listeners.forEach((listener) => listener());
}
function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

/** Whether a paid sale is still printing by itself. A copy asked for now would run into it. */
export function useReceiptPrinting(): boolean {
  return useSyncExternalStore(subscribe, () => onTheirWay > 0);
}

/** Counts one receipt until it is done. The browser prints nothing by itself. */
function onItsWay(): () => void {
  if (!canUseNativeHardware()) return () => undefined;
  let open = true;
  count(1);
  return () => {
    if (open) count(-1);
    open = false;
  };
}

/**
 * Prints the receipt, opens the drawer and gives the points of a paid sale,
 * wherever the till is by then. Only a closed register or another person stops it.
 */
export function finishSale({ scope, print, ticketOrderId, points }: PaidSale, t: Translate): Promise<void> {
  // Remembered: the same person coming back does not bring an old receipt back.
  let stopped = handedOver(scope);
  if (stopped) return Promise.resolve();
  const stop = subscribeCloseIdentity(() => {
    stopped ||= handedOver(scope);
  });
  const mayGoOn = () => !(stopped ||= handedOver(scope));

  const pointsGiven = points
    ? earnPointsAfterPayment(points)
        .then((earn) => {
          if (mayGoOn() && earn && earn.earned > 0) {
            toast.success(t('payment.checkout.loyaltyEarned', { count: earn.earned }));
          }
        })
        .catch(() => {
          // Points are non-critical; never surface an unhandled rejection
          // after a successful checkout.
        })
    : Promise.resolve();

  const ticket = ticketOrderId
    ? settleWithin(openCounterTicket(ticketOrderId), TICKET_WAIT_MS)
    : Promise.resolve(null);

  const { printer, kickDrawer, orderNumber: number } = print;
  const warnDrawer = (error: string) =>
    toast.warning(t('payment.checkout.drawerFailed', { number, error }));
  const openOwnDrawer = async () => {
    const drawer = await openDrawer(printer);
    if (drawer.kind === 'drawer_failed' && mayGoOn()) warnDrawer(drawer.error);
  };

  // The customer's change never waits for paper, where the drawer can be parted from it.
  const ownDrawer = kickDrawer && drawerHasOwnCommand(printer);
  const drawerOpened = ownDrawer ? openOwnDrawer() : Promise.resolve();

  // Where it cannot, the cashier hears at once why the drawer stays shut.
  let told = false;
  let notice: ReturnType<typeof setTimeout> | undefined;
  const tellIfNoAnswer = (ms: number) => {
    clearTimeout(notice);
    if (!kickDrawer || ownDrawer || told) return;
    notice = setTimeout(() => {
      if (!mayGoOn()) return;
      told = true;
      toast.warning(t('payment.checkout.printerNoAnswer', { number }));
    }, Math.max(0, ms));
  };
  tellIfNoAnswer((askedAt ?? Date.now() + TICKET_WAIT_MS) + NO_ANSWER_MS - Date.now());
  const done = onItsWay();

  const printed = settleWithin(printing, PRINT_TURN_MS).then(async () => {
    clearTimeout(notice);
    const renniliUrl = (await ticket) ?? undefined;
    if (!mayGoOn()) return;
    const asked = Date.now();
    askedAt = asked;
    tellIfNoAnswer(NO_ANSWER_MS);
    // A printer that never answers must not keep the Print button closed either.
    const givenUp = setTimeout(done, PRINT_TURN_MS);
    const result = await printReceiptAndOpenDrawer({ ...print, renniliUrl, kickDrawer: kickDrawer && !ownDrawer }).catch(
      (error: unknown): PrintOutcome => ({ kind: 'print_failed', error: error instanceof Error ? error.message : String(error) })
    );
    clearTimeout(notice);
    clearTimeout(givenUp);
    if (askedAt === asked) askedAt = null;
    if (result.kind !== 'print_failed' || !mayGoOn()) return;
    toast.warning(t('payment.checkout.receiptNotPrinted', { number, error: result.error }));
    // The cash still has to go somewhere when only the paper failed.
    if (kickDrawer && !ownDrawer) await openOwnDrawer();
  }).finally(done);
  // A sale that could not finish must not keep the next one from printing.
  printing = printed.catch(() => undefined);

  return Promise.all([printed, drawerOpened, pointsGiven]).then(() => undefined).finally(stop);
}
