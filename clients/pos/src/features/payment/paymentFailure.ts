import { toast } from 'sonner';
import { reportPaymentRefusal } from '../../shared/services/observability/appErrors';
import { isRetryableTransportError, isServerFault, statusOf } from '../../shared/utils/errorClassify';
import { errorText, refusalKey, serverText, TranslatableError } from '../../shared/utils/translatableError';
import { NoOpenRegisterSessionError } from '../close-session/closeSessionWorkflow';
import { DrawerTradeError, UnansweredRequestError } from '../close-session/drawerTrade';
import { GiftOrderUnconfirmed } from './giftSettlement';

/** Reasons the server gives that a cashier can act on, by their exact English message. */
const REASONS = new Map<string, string>([
  ['The register session is not open for this cashier', 'payment.failed.reason.register'],
  ['Original register session unavailable', 'payment.failed.reason.register'],
  ['gift_payment_drawer_closed', 'payment.failed.reason.register'],
  ["You don't have permission to access this resource", 'payment.failed.reason.notAllowed'],
  ['Add a customer to put this order on account', 'payment.onAccount.needsCustomer'],
  ['Insufficient gift card balance', 'payment.checkout.giftCardRequired'],
]);
const ALREADY_PAID = new Set(['Order is already paid', 'Order is not unpaid']);
/** Long enough to read what to do next. */
const SHOWN_MS = 12_000;

type Translate = (key: string) => string;

/** A sale that stopped: what became of it, and the server's reason when the cashier can use it. */
export class PaymentFailure extends TranslatableError {
  readonly reasonKey?: string;
  constructor(error: unknown, key: string) {
    const message = serverText(error);
    super(message || key, key);
    this.name = 'PaymentFailure';
    this.reasonKey = REASONS.get(message) ?? refusalKey(error);
    const status = statusOf(error);
    if (!this.reasonKey && status !== null && isRefusal(error)) reportPaymentRefusal(key, status, message);
  }
}

/** Whether the server refused, rather than failed or did not answer. An unanswered send has a status of its own. */
const isRefusal = (error: unknown): boolean =>
  !(error instanceof UnansweredRequestError) && statusOf(error) !== null && !isServerFault(error);

/** Errors that say themselves what happened. */
const isNamed = (error: unknown): error is TranslatableError =>
  error instanceof TranslatableError && !(error instanceof UnansweredRequestError);

/** A new order was not saved, or nobody knows whether it was. */
export function saleNotSaved(error: unknown): TranslatableError {
  if (isNamed(error)) return error;
  if (!isRefusal(error)) return new PaymentFailure(error, 'payment.failed.saleUnconfirmed');
  return new PaymentFailure(
    error,
    statusOf(error) === 403 ? 'payment.failed.saleNotAllowed' : 'payment.failed.saleRefused',
  );
}

/** A saved order did not take the changes made to it. Saving it again does no harm. */
export function changesNotSaved(error: unknown): TranslatableError {
  return isNamed(error) ? error : new PaymentFailure(error, 'payment.failed.changesNotSaved');
}

/** The order is saved, but its payment was not taken, or nobody knows whether it was. */
export function chargeFailed(error: unknown): Error {
  if (isNamed(error) || error instanceof GiftOrderUnconfirmed) return error;
  if (!isRefusal(error) || isRetryableTransportError(error)) return new PaymentFailure(error, 'payment.failed.unconfirmed');
  // "Saved but not paid" would be wrong, and a second payment too.
  if (ALREADY_PAID.has(serverText(error))) {
    return new TranslatableError(serverText(error), 'payment.failed.alreadyPaid');
  }
  return new PaymentFailure(error, 'payment.failed.paymentRefused');
}

/** What to show for a sale that stopped. `charged` is set once the server took the payment. */
export function paymentErrorText(error: unknown, t: Translate, charged = false): string {
  if (charged) return t('payment.failed.unconfirmed');
  if (isNamed(error) && error instanceof DrawerTradeError) return t('payment.failed.register');
  if (error instanceof NoOpenRegisterSessionError) return t('closeSession.noOpenSession');
  // The steps above name their own failures. What is left of the requests is reading the order.
  const reading = !(error instanceof Error) || error instanceof TypeError || statusOf(error) !== null;
  if (reading && !isNamed(error) && !refusalKey(error)) return t('payment.multi.loadFailed');
  return errorText(error, t, 'payment.paymentFailed');
}

export function showPaymentError(error: unknown, t: Translate, charged = false): void {
  const text = paymentErrorText(error, t, charged);
  if (!(error instanceof PaymentFailure) || charged) {
    toast.error(text);
    return;
  }
  toast.error(text, {
    description: error.reasonKey && t(error.reasonKey),
    duration: SHOWN_MS,
  });
}
