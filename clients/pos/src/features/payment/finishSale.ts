import { resolveTenantBusinessId } from '@voxire/api';
import { getI18n } from 'react-i18next';
import { toast } from 'sonner';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useUserStore } from '../../shared/stores/userStore';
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

/**
 * Prints the receipt, opens the drawer and gives the points of a paid sale,
 * wherever the till is by then. Only a closed register or another person stops it.
 */
export function finishSale({ scope, print, ticketOrderId, points }: PaidSale): Promise<void> {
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
            toast.success(getI18n().t('payment.checkout.loyaltyEarned', { count: earn.earned }));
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
    toast.warning(getI18n().t('payment.checkout.drawerFailed', { number, error }));
  const openOwnDrawer = async () => {
    const drawer = await openDrawer(printer);
    if (drawer.kind === 'drawer_failed' && mayGoOn()) warnDrawer(drawer.error);
  };

  // The customer's change never waits for paper, where the drawer can be parted from it.
  const ownDrawer = kickDrawer && drawerHasOwnCommand(printer);
  const drawerOpened = ownDrawer ? openOwnDrawer() : Promise.resolve();

  // Where it cannot, the cashier hears at once why the drawer stays shut.
  const lateNotice =
    kickDrawer && !ownDrawer
      ? setTimeout(
          () => {
            if (mayGoOn()) toast.warning(getI18n().t('payment.checkout.printerNoAnswer', { number }));
          },
          Math.max(0, (askedAt ?? Date.now() + TICKET_WAIT_MS) + NO_ANSWER_MS - Date.now())
        )
      : undefined;

  const printed = settleWithin(printing, PRINT_TURN_MS).then(async () => {
    clearTimeout(lateNotice);
    const renniliUrl = (await ticket) ?? undefined;
    if (!mayGoOn()) return;
    const asked = Date.now();
    askedAt = asked;
    const result = await printReceiptAndOpenDrawer({ ...print, renniliUrl, kickDrawer: kickDrawer && !ownDrawer }).catch(
      (error: unknown): PrintOutcome => ({ kind: 'print_failed', error: error instanceof Error ? error.message : String(error) })
    );
    if (askedAt === asked) askedAt = null;
    if (result.kind !== 'print_failed' || !mayGoOn()) return;
    toast.warning(getI18n().t('payment.checkout.receiptNotPrinted', { number, error: result.error }));
    // The cash still has to go somewhere when only the paper failed.
    if (kickDrawer && !ownDrawer) await openOwnDrawer();
  });
  // A sale that could not finish must not keep the next one from printing.
  printing = printed.catch(() => undefined);

  return Promise.all([printed, drawerOpened, pointsGiven]).then(() => undefined).finally(stop);
}
