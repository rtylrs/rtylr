import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import i18n, { switchLanguage } from '../../test/i18n';
import { DrawerTradeError, UnansweredRequestError } from '../close-session/drawerTrade';
import { NoOpenRegisterSessionError } from '../close-session/closeSessionWorkflow';
import { OrderTotalChangedError } from '../orders/orderTotal';
import { buildCheckoutOrder, processCheckout } from './checkoutWorkflow';
import { GiftOrderUnconfirmed } from './giftSettlement';
import { finalizeMultiPayment } from './multiPaymentWorkflow';
import { changesNotSaved, chargeFailed, showPaymentError, saleNotSaved } from './paymentFailure';
import { saveOrderToSplit } from './splitBillWorkflow';

const toast = vi.hoisted(() => ({ error: vi.fn<(text: string, options?: { description?: string }) => void>() }));
vi.mock('sonner', () => ({ toast }));
const reportPaymentRefusal = vi.hoisted(() => vi.fn());
vi.mock('../../shared/services/observability/appErrors', () => ({ reportPaymentRefusal }));

beforeEach(() => {
  setTestBusinessToken(88);
  reportPaymentRefusal.mockClear();
});
afterEach(clearTestBusinessToken);

const t = (key: string) => i18n.t(key);
/** The message on screen, and the reason under it after a bar. */
const shown = (error: unknown, sale: Parameters<typeof showPaymentError>[2] = {}): string => {
  toast.error.mockClear();
  showPaymentError(error, t, sale);
  const [text, options] = toast.error.mock.calls[0];
  return options?.description ? `${text} | ${options.description}` : text;
};
/** What a generated client throws. */
const refused = (statusCode: number, message = 'some reason') =>
  Object.assign(new Error(`unexpected status ${statusCode}`), { statusCode, body: JSON.stringify({ message }) });
/** What the client for extras, combos and saved orders throws: no Error, and another field. */
const compat = (status: number, message = 'some reason') => ({ status, code: 'X', message });
const lost = () => new TypeError('Failed to fetch');

const REFUSED = 'The sale was not saved. No payment was recorded.';
const NOT_ALLOWED = 'The sale was not saved. You do not have permission to sell here. Ask a manager.';
const NOT_SURE_SAVED =
  'We could not confirm that the sale was saved. No payment was recorded. Look under Orders before you ring it up again.';
const NOT_PAID = 
  'Do not take the money twice. The order is saved, but its payment is not recorded. Try again or ask a manager, and do not enter the order again.';
const NOT_SURE_PAID = 'We could not confirm the payment. Check the order before taking money again.';
const PAID = 'This order is already paid. No second payment was recorded.';
const REGISTER = 'Could not check your register. No payment was recorded. Check your connection, then try again.';
const CHANGES = 'The changes to this order could not be saved. No payment was recorded. Try again, or ask a manager.';
const PIN = 'PIN sign-in has expired: enter your PIN again';
const PIN_ENDED = 'Your PIN sign-in has ended. Enter your PIN again.';
const CLOSED = 'The register session is not open for this cashier';
const CLOSED_HERE = 'The register for this order is closed or at another location. Check that yours is open here.';
const NO_DISCOUNTS = 'Your POS settings do not allow discounts. Ask a manager.';
const NO_ACCESS = "You don't have permission to access this resource";

const checkout = (over: Partial<Parameters<typeof processCheckout>[0]> = {}) =>
  processCheckout({
    order: buildCheckoutOrder({ id: 'local-1', items: [], subtotal: 5, tax: 0, total: 5, createdAt: '2026-12-30T00:00:00Z' }),
    payload: { items: [] } as never,
    method: 'cash',
    createOrder: vi.fn(async () => ({ orderId: '77' })),
    chargeOrder: vi.fn(async () => {}),
    enqueueOffline: vi.fn(),
    recordCashSale: vi.fn(),
    ...over,
  }).then(() => 'paid', (error: unknown) => shown(error));

describe('a new sale the server does not save', () => {
  it.each([
    [refused(403), NOT_ALLOWED],
    [refused(400), REFUSED],
    [refused(422), REFUSED],
    [refused(400, CLOSED), `${REFUSED} | ${CLOSED_HERE}`],
    [refused(403, NO_ACCESS), NOT_ALLOWED],
    [refused(403, 'You cannot apply discounts'), `${REFUSED} | ${NO_DISCOUNTS}`],
    [compat(403, 'You cannot apply discounts'), `${REFUSED} | ${NO_DISCOUNTS}`],
    [compat(403), NOT_ALLOWED],
    [compat(400), REFUSED],
  ])('%# says so and what to do', async (error, text) => {
    const [chargeOrder, enqueueOffline, recordCashSale] = [vi.fn(), vi.fn(), vi.fn()];
    expect(await checkout({
      createOrder: () => Promise.reject(error), chargeOrder, enqueueOffline, recordCashSale,
    })).toBe(text);
    for (const call of [chargeOrder, enqueueOffline, recordCashSale]) expect(call).not.toHaveBeenCalled();
  });

  it.each([refused(500), compat(503), compat(0), lost(), new UnansweredRequestError()])(
    '%# is not sure without a clear answer', async (error) => {
      expect(await checkout({ method: 'card', createOrder: () => Promise.reject(error) })).toBe(NOT_SURE_SAVED);
    });

  it('is not sure either when the answer has no order', async () => {
    expect(await checkout({ method: 'card', createOrder: async () => ({}) })).toBe(NOT_SURE_SAVED);
  });

  it('never queues a cash sale whose send was given up, since it may have been saved', async () => {
    const enqueueOffline = vi.fn();
    expect(await checkout({ createOrder: () => Promise.reject(new UnansweredRequestError()), enqueueOffline })).toBe(NOT_SURE_SAVED);
    expect(enqueueOffline).not.toHaveBeenCalled();
  });

  it('keeps a cash sale without an answer on the till, as before', async () => {
    const enqueueOffline = vi.fn();
    expect(await checkout({ createOrder: () => Promise.reject(lost()), enqueueOffline })).toBe('paid');
    expect(enqueueOffline).toHaveBeenCalledOnce();
  });
});

describe('a payment the server does not take', () => {
  it.each([
    [refused(400, 'Amount paid is less than order total'), NOT_PAID],
    [refused(400, CLOSED), `${NOT_PAID} | ${CLOSED_HERE}`],
    [refused(403, NO_ACCESS), `${NOT_PAID} | Your account may not take payments at this location.`],
    [refused(409, 'Order is already paid'), PAID],
    [refused(500), NOT_SURE_PAID],
    [refused(429), NOT_SURE_PAID],
    [refused(409, 'Order is not unpaid'), NOT_SURE_PAID],
    [refused(409, 'Payment key already used'), NOT_SURE_PAID],
    [refused(409, 'Existing payment requires reconciliation'), NOT_SURE_PAID],
    [refused(409, 'Existing gift card payment requires reconciliation'), NOT_SURE_PAID],
    [Object.assign(new Error('409'), {
      statusCode: 409, body: JSON.stringify({ error: 'Idempotency-Key was already used with a different request' }),
    }), NOT_SURE_PAID],
    [lost(), NOT_SURE_PAID],
    [new UnansweredRequestError(), NOT_SURE_PAID],
    [refused(401, PIN), `${NOT_PAID} | ${PIN_ENDED}`],
  ])('%# is told the same way on Payment and Multi payment', async (error, text) => {
    const recordCashSale = vi.fn();
    expect(await checkout({ chargeOrder: () => Promise.reject(error), recordCashSale })).toBe(text);
    expect(recordCashSale).not.toHaveBeenCalled();
    const multi = await finalizeMultiPayment({
      orderId: '77', payments: [{ id: 'a', method: 'cash', amount: 5, createdAt: '' }], chargeOrder: () => Promise.reject(error),
    }).catch((thrown: unknown) => shown(thrown));
    expect(multi).toBe(text);
  });
});

describe('changes to a saved order', () => {
  it.each([
    [compat(400), CHANGES],
    [compat(500), CHANGES],
    [compat(400, 'Discount exceeds your allowed limit'), `${CHANGES} | This discount is above your allowed limit. Ask a manager.`],
    [new UnansweredRequestError(), CHANGES],
    [new OrderTotalChangedError(), 'The total of this order has changed. Check the new total, then confirm again.'],
  ])('%# are named when they are not saved', async (error, text) => {
    const chargeOrder = vi.fn();
    expect(await checkout({ existingOrderId: 77, persistExistingOrder: () => Promise.reject(error), chargeOrder })).toBe(text);
    expect(chargeOrder).not.toHaveBeenCalled();
    expect(shown(changesNotSaved(error))).toBe(text);
  });
});

describe('Split', () => {
  const save = (over: Partial<Parameters<typeof saveOrderToSplit>[0]>) =>
    saveOrderToSplit({ serverOrderId: null, createOrder: vi.fn(), ...over }).then(String, (error: unknown) => shown(error));

  it.each([
    [refused(403), NOT_ALLOWED],
    [compat(400), REFUSED],
    [refused(500), NOT_SURE_SAVED],
    [new DrawerTradeError(), REGISTER],
  ])('%# says why a new order was not saved', async (error, text) => {
    expect(await save({ createOrder: () => Promise.reject(error) })).toBe(text);
  });

  it('says why a saved order was not saved again', async () => {
    expect(await save({ serverOrderId: 77, persistExistingOrder: () => Promise.reject(compat(400)) })).toBe(CHANGES);
  });
});

describe('the reason the server gives', () => {
  it('goes to the log when the cashier cannot use it, and is not shown', () => {
    expect(shown(chargeFailed(refused(400, 'Amount paid is less than order total')))).toBe(NOT_PAID);
    expect(reportPaymentRefusal).toHaveBeenCalledExactlyOnceWith(
      'payment.failed.paymentRefused', 400, 'Amount paid is less than order total');
  });

  it('is not logged when it is shown, or when there was no refusal', () => {
    for (const error of [refused(400, CLOSED), refused(401, PIN), refused(500), lost()]) chargeFailed(error);
    saleNotSaved(new UnansweredRequestError());
    expect(reportPaymentRefusal).not.toHaveBeenCalled();
  });
});

describe('a card or QR payment, which was taken before the sale is sent', () => {
  it.each([['on_account'], ['gift_card']])('does not speak of money for a refused payment by %s', (method) => {
    const text = 'The order is saved, but its payment is not recorded. Try again or ask a manager, and do not enter the order again.';
    expect(shown(chargeFailed(refused(400)), { methods: [method] })).toBe(text);
    expect(shown(chargeFailed(refused(400)), { methods: ['on_account', 'gift_card'] })).toBe(text);
  });
  it.each([[['cash']], [['card']], [['qr']], [['gift_card', 'cash']], [[]]])(
    'forbids to take the money twice for a refused payment by %j',
    (methods) => {
      expect(shown(chargeFailed(refused(400)), { methods })).toMatch(/^Do not take the money twice\. The order is saved/);
    }
  );
  it.each(['card', 'qr'])('comes with a warning by %s', (method) => {
    const sale = { methods: ['cash', method] };
    const twice = 'Do not take the money twice.';
    expect(shown(saleNotSaved(refused(400)), sale)).toBe(`${twice} ${REFUSED}`);
    expect(shown(saleNotSaved(refused(403)), sale)).toBe(`${twice} ${NOT_ALLOWED}`);
    expect(shown(saleNotSaved(lost()), sale)).toBe(`${twice} ${NOT_SURE_SAVED}`);
    expect(shown(changesNotSaved(refused(400)), sale)).toBe(`${twice} ${CHANGES}`);
    expect(shown(new DrawerTradeError(), sale)).toBe(`${twice} ${REGISTER}`);
    expect(shown(chargeFailed(refused(400)), sale)).toBe(NOT_PAID);
    expect(shown(saleNotSaved(refused(400)), { methods: ['cash'] })).toBe(REFUSED);
  });
});

describe('the text on screen', () => {
  it('names the register check, and never says that nothing was recorded after a charge', () => {
    expect(shown(new DrawerTradeError())).toBe(REGISTER);
    expect(shown(new DrawerTradeError(), { charged: true })).toBe(NOT_SURE_PAID);
    expect(shown(new NoOpenRegisterSessionError())).toBe('No open register session found.');
  });

  it('says that the order could not be read, not what the browser says', () => {
    for (const error of [lost(), refused(500), compat(0), new UnansweredRequestError()]) {
      expect(shown(error)).toBe('Could not load the order to charge');
    }
  });

  it('keeps a text that is there already', () => {
    expect(shown(refused(401, PIN))).toBe(t('pinSettings.signInAgain'));
    expect(chargeFailed(new GiftOrderUnconfirmed())).toBeInstanceOf(GiftOrderUnconfirmed);
  });

  it.each(['ar', 'fr'] as const)('is translated into %s', async (language) => {
    await switchLanguage(language);
    const texts = [
      saleNotSaved(refused(403)), saleNotSaved(refused(400)), saleNotSaved(lost()), changesNotSaved(refused(400)),
      chargeFailed(refused(400)), chargeFailed(refused(409, 'Order is already paid')), chargeFailed(lost()), new DrawerTradeError(),
      chargeFailed(refused(400, CLOSED)), chargeFailed(refused(403, NO_ACCESS)),
    ].map((error) => shown(error));
    expect(new Set(texts).size).toBe(10);
    for (const text of texts) {
      expect(text).not.toMatch(/payment\.failed|recorded|could not/i);
      if (language === 'ar') expect(text).toMatch(/^[\u0600-\u06ff\s.،|]+$/);
    }
  });
});
