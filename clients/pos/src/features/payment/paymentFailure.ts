import { toast } from 'sonner';
import { reportPaymentRefusal } from '../../shared/services/observability/appErrors';
import { isKeyAlreadyUsed, isRetryableTransportError, isServerFault, statusOf } from '../../shared/utils/errorClassify';
import { errorText, refusalKey, serverText, TranslatableError } from '../../shared/utils/translatableError';
import { NoOpenRegisterSessionError } from '../close-session/closeSessionWorkflow';
import { UnansweredRequestError } from '../close-session/drawerTrade';
import { GiftOrderUnconfirmed, hasPendingGift } from './giftSettlement';

/** Reasons the server gives that a cashier can act on, by their exact English message. */
const REASONS = new Map<string, string>([
  ['The register session is not open for this cashier', 'payment.failed.reason.register'],
  ['gift_payment_drawer_closed', 'payment.failed.reason.register'],
  ["You don't have permission to access this resource", 'payment.failed.reason.notAllowed'],
  ['Add a customer to put this order on account', 'payment.onAccount.needsCustomer'],
  ['Insufficient gift card balance', 'payment.checkout.giftCardRequired'],
]);
/** Refusals that leave open whether an earlier payment of this order was taken. */
const UNCERTAIN = new Set([
  'Order is not unpaid',
  'Payment key already used',
  'Existing payment requires reconciliation',
  'Existing gift card payment requires reconciliation',
]);
/** Texts that speak of the server alone. The card or QR payment itself was taken before. */
const NOT_RECORDED = new Set([
  'payment.failed.saleRefused',
  'payment.failed.saleNotAllowed',
  'payment.failed.saleUnconfirmed',
  'payment.failed.changesNotSaved',
  'payment.failed.register',
]);
/** What the errors of a failed register check are called, before a sale and during it. */
const REGISTER_CHECKS = new Set(['closeSession.verifyDrawer', 'closeSession.closeError']);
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
  // A 403 with a reason of its own is about a discount or the PIN, not about selling here.
  const notAllowed = statusOf(error) === 403 && !refusalKey(error);
  return new PaymentFailure(error, notAllowed ? 'payment.failed.saleNotAllowed' : 'payment.failed.saleRefused');
}

/** A saved order did not take the changes made to it. Saving it again does no harm. */
export function changesNotSaved(error: unknown): TranslatableError {
  return isNamed(error) ? error : new PaymentFailure(error, 'payment.failed.changesNotSaved');
}

/** The order is saved, but its payment was not taken, or nobody knows whether it was. */
export function chargeFailed(error: unknown): Error {
  if (isNamed(error) || error instanceof GiftOrderUnconfirmed) return error;
  if (!isRefusal(error) || isRetryableTransportError(error) || isKeyAlreadyUsed(error) || UNCERTAIN.has(serverText(error))) {
    return new PaymentFailure(error, 'payment.failed.unconfirmed');
  }
  // "Saved but not paid" would be wrong, and a second payment too.
  if (serverText(error) === 'Order is already paid') {
    return new TranslatableError(serverText(error), 'payment.failed.alreadyPaid');
  }
  return new PaymentFailure(error, 'payment.failed.paymentRefused');
}

interface FailedSale {
  /** The server took this payment before something else failed. */
  charged?: boolean;
  /** The order that was being paid, when there is one. */
  orderId?: string | number | null;
  /** How it was being paid. */
  methods?: readonly string[];
}

function textKey(error: unknown, { charged, orderId }: FailedSale): string | undefined {
  if (charged) return 'payment.failed.unconfirmed';
  const register = isNamed(error) && REGISTER_CHECKS.has(error.key);
  // An earlier try with a gift card got no answer, and may have been taken.
  if ((register || error instanceof PaymentFailure) && hasPendingGift(orderId)) return 'payment.failed.unconfirmed';
  if (register) return 'payment.failed.register';
  if (error instanceof NoOpenRegisterSessionError) return 'closeSession.noOpenSession';
  if (isNamed(error)) return error.key;
  // The steps above name their own failures. What is left of the requests is reading the order.
  const reading = !(error instanceof Error) || error instanceof TypeError || statusOf(error) !== null;
  return reading && !refusalKey(error) ? 'payment.multi.loadFailed' : undefined;
}

/** Tells the cashier what became of a sale that stopped, and why when that is known. */
export function showPaymentError(error: unknown, t: Translate, sale: FailedSale = {}): void {
  const key = textKey(error, sale);
  if (!key?.startsWith('payment.failed.')) {
    toast.error(key ? t(key) : errorText(error, t, 'payment.paymentFailed'));
    return;
  }
  const { methods = [] } = sale;
  const taken = methods.some((method) => method === 'card' || method === 'qr');
  // Nobody hands over money for these.
  const noMoney = methods.length > 0 && methods.every((method) => method === 'on_account' || method === 'gift_card');
  const twice = (key === 'payment.failed.paymentRefused' && !noMoney) || (taken && NOT_RECORDED.has(key));
  const reasonKey = error instanceof PaymentFailure && !sale.charged ? error.reasonKey : undefined;
  toast.error(twice ? `${t('payment.failed.notTwice')} ${t(key)}` : t(key), {
    // The text for a seller who may not sell here says so already.
    description: reasonKey && key !== 'payment.failed.saleNotAllowed' ? t(reasonKey) : undefined,
    duration: SHOWN_MS,
    // On a phone the other messages lie over the button that confirms the payment.
    position: 'top-center',
  });
}
