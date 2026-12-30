import { useOrderTrade } from '../orders/useOrderTrade';
import { DrawerTradeError } from '../close-session/drawerTrade';
import { BUSINESS_ID_HEADER, createOneKitClient, getOneKitErrorMessage } from '@voxire/api';
import { validateProcessRefundResponse } from '@voxire/voxie/pos/orders/refunds/v1/types';
import { ApiError, OrderRefundServiceClient, RequestValidationError } from '@voxire/voxie/pos/orders/refunds/v1/client';
import { OrderServiceClient } from '@voxire/voxie/pos/orders/v1/client';
import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import React, { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useNavigate, useParams } from 'react-router-dom';
import { toast } from 'sonner';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import ScreenLayout from '../../layouts/ScreenLayout';
import ReasonPicker from '../../shared/components/ReasonPicker';
import {
  NO_CHOICE,
  choicePayload,
  choiceReady,
  type ReasonChoice,
} from '../../shared/services/reasons/reasonChoice';
import ConfirmModal from '../../shared/components/ConfirmModal';
import ManagerRequired from '../../shared/components/ManagerRequired';
import ReadAs from '../../shared/components/ReadAs';
import { useCapabilities } from '../../shared/hooks/useCapabilities';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { formatExactCurrency } from '../../shared/utils/format';
import { cashChoice, cashFits, cashLimit, leftToRefund, readMoney, type CashPart, type TypedMoney } from './refundCash';
import { processRefund } from './refundWorkflow';
import { forgetSentRefund, keepSentRefund, readSentRefund, type SentRefund } from './sentRefund';
import { isRetryableTransportError } from '../../shared/utils/errorClassify';
import { refundRefusal } from '../../shared/utils/orderStatus';
import { withinLimit } from '../offline-queue/sendLimit';
import { errorText, TranslatableError } from '../../shared/utils/translatableError';

const orderRefundClient = createOneKitClient(OrderRefundServiceClient, 'pos');
const orderClient = createOneKitClient(OrderServiceClient, 'pos');

// The value is the reason the server records, so it stays English; only the
// label a cashier picks from is translated.
const REASONS = [
  { value: 'Customer complaint', key: 'customerComplaint' },
  { value: 'Wrong item', key: 'wrongItem' },
  { value: 'Quality issue', key: 'qualityIssue' },
  { value: 'Service delay', key: 'serviceDelay' },
  { value: 'Manager decision', key: 'managerDecision' },
  { value: 'Other', key: 'other' },
] as const;

/** How long the screen waits for the order before it offers to read it again. */
const READ_LIMIT_MS = 10_000;

/** Why an order could not be read. */
type Unread = 'connection' | 'denied' | 'missing';

function unreadReason(error: unknown): Unread {
  if (!(error instanceof ApiError)) return 'connection';
  if (error.statusCode === 403) return 'denied';
  return error.statusCode === 404 ? 'missing' : 'connection';
}

type Refusal = 'register' | 'cashLeft' | 'tooMuch' | 'cashPart' | 'notPaid' | 'onAccount' | 'noRefunds';

/**
 * Refusals the server gives only after it looked for the key and did not find
 * it, by its words for them. They answer an earlier try too: no money moved.
 */
const REFUSALS: Record<string, Refusal | undefined> = {
  'Open a register at this location to refund cash': 'register',
  'The cash part is more than the cash left to refund on this order': 'cashLeft',
  'Refund exceeds order total': 'tooMuch',
  'Cash part is more than the refund': 'cashPart',
  'Order has not been paid': 'notPaid',
  "This order is on the customer's account, so it is not refunded from the drawer": 'onAccount',
  'Your POS settings do not allow refunds': 'noRefunds',
};

/** The refusal in these words, or undefined for an answer that does not settle the refund. */
function refusalOf(error: unknown): Refusal | 'giftCard' | undefined {
  if (!(error instanceof ApiError)) return undefined;
  const words = getOneKitErrorMessage(error, '');
  if (error.statusCode === 409 && words === 'Gift card payments cannot be refunded') return 'giftCard';
  return REFUSALS[words];
}

/** What the cashier was asked to confirm: only this is sent, whatever the screen reads later. */
interface Asked {
  orderId: string | undefined;
  amount: number;
  cashPart: CashPart;
}

function cashOf({ amount, cashPart }: Asked): number {
  if (cashPart === 'all') return amount;
  return cashPart === 'none' ? 0 : cashPart;
}

const RefundScreen: React.FC = () => {
  const { t, i18n } = useTranslation();
  const locale = i18n.resolvedLanguage || i18n.language;
  const currency = useTillCurrencyStore((s) => s.drawerCurrency ?? s.base?.code ?? 'USD');
  const money = (value: number) => formatExactCurrency(value, currency);
  const { orderId } = useParams<{ orderId: string }>();
  const trade = useOrderTrade('refund', orderId);
  const confirmedFor = useRef<() => boolean>(() => false);
  const navigate = useNavigate();
  const [amount, setAmount] = useState('');
  const [reason, setReason] = useState<string>(REASONS[0].value);
  // With the Register on, the reason comes from the owner's list, with a note.
  const reasonLists = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  const [choice, setChoice] = useState<ReasonChoice>(NO_CHOICE);
  const [fullRefund, setFullRefund] = useState(true);
  const [confirm, setConfirm] = useState(false);
  const [asked, setAsked] = useState<Asked>();
  // Sent and not answered. It outlives this screen: a reload or another visit finds it.
  const [unanswered, setUnanswered] = useState<{ orderId: string; refund: SentRefund } | undefined>(() => {
    const refund = orderId ? readSentRefund(orderId) : null;
    return orderId && refund ? { orderId, refund } : undefined;
  });
  const waiting = unanswered && unanswered.orderId === orderId ? unanswered.refund : undefined;
  const [refusedOrderId, setRefusedOrderId] = useState<string>();
  const giftRefundRefused = !!orderId && refusedOrderId === orderId;
  const [refusal, setRefusal] = useState<{ orderId?: string; kind: Refusal }>();
  const refused = refusal && refusal.orderId === orderId ? refusal.kind : undefined;
  // One key per order on this screen: the server records at most one refund
  // for it, so a retry after a lost answer can never pay out twice.
  const refundKey = useRef<{ orderId?: string; key: string }>({ key: '' });
  const keyFor = (id: string | undefined): string => {
    if (refundKey.current.orderId !== id || !refundKey.current.key) {
      refundKey.current = { orderId: id, key: crypto.randomUUID() };
    }
    return refundKey.current.key;
  };
  const [busy, setBusy] = useState(false);
  // A disabled button alone is not enough: two clicks in one tick both read
  // `busy === false`, so the guard is a ref that flips before the first await.
  const refundingRef = useRef(false);
  // Set while a refund of this order is sent and not settled: reading the order
  // again after a refusal must not change the screen under it.
  const sentFor = useRef<string | undefined>(undefined);
  const recordCashRefund = useCashDrawerStore((s) => s.recordCashRefund);
  const { canRefund } = useCapabilities();
  // The order says how much can go back and in which way, so nothing is offered
  // until it is read.
  const [order, setOrder] = useState<Order | null>(null);
  const [unreadOrder, setUnreadOrder] = useState<{ orderId?: string; why: Unread }>();
  const [readAttempt, setReadAttempt] = useState(0);
  const [picked, setPicked] = useState<{ orderId?: string; method: 'cash' | 'other' }>();
  const refundMethod = picked && picked.orderId === orderId ? picked.method : undefined;
  const [typedCash, setTypedCash] = useState<{ orderId?: string; full: boolean; value: string }>();
  const applyDetail = (detail: Order) => {
    setOrder(detail);
    if (detail.paymentMethod && detail.paymentMethod !== 'cash') setPicked({ orderId, method: 'other' });
    else setPicked((kept) => (kept && kept.orderId === orderId ? kept : { orderId, method: 'cash' }));
  };

  // A sale that is not on the server yet has no number the server knows.
  const onServer = Number.isInteger(Number(orderId)) && Number(orderId) > 0;
  useEffect(() => {
    if (!onServer) return;
    let active = true;
    withinLimit(orderClient.getOrderDetail({ orderId: String(Number(orderId)) }), READ_LIMIT_MS)
      .then((res) => {
        if (!active) return;
        if (res.order && res.order.id === orderId) applyDetail(res.order);
        else setUnreadOrder({ orderId, why: 'connection' });
      })
      .catch((error: unknown) => {
        if (active) setUnreadOrder({ orderId, why: unreadReason(error) });
      });
    return () => {
      active = false;
    };
  }, [orderId, onServer, readAttempt]);

  const read = order?.id === orderId ? order : null;
  const cash = cashChoice(read);
  const left = leftToRefund(read);
  const nothingLeft = fullRefund && !!read?.refunded && left === 0;
  const typedAmount = readMoney(amount, locale);
  const typedTotal = 'value' in typedAmount ? typedAmount.value : 0;
  const refundTotal = fullRefund ? left : typedTotal;
  const limit = cashLimit(cash, refundMethod === 'cash', refundTotal);
  const mostCash = limit !== null && refundTotal > 0 ? Math.min(limit, refundTotal) : limit;
  // A full refund starts from the cash left on the order; a partial one starts
  // empty, because only the cashier knows which part goes back.
  const cashInput =
    typedCash && typedCash.orderId === orderId && typedCash.full === fullRefund
      ? typedCash.value
      : fullRefund && mostCash !== null
        ? String(mostCash)
        : '';
  const typedCashPart = readMoney(cashInput, locale);
  const cashPart: CashPart | null =
    cash.kind === 'other'
      ? 'none'
      : limit !== null
        ? 'value' in typedCashPart && cashFits(typedCashPart.value, refundTotal, limit)
          ? typedCashPart.value
          : null
        : refundMethod === 'cash'
          ? 'all'
          : 'none';

  /** Shows nothing of the order until it is read again. */
  const readOrderAgain = () => {
    setOrder((shown) => (shown?.id === orderId ? null : shown));
    setUnreadOrder((shown) => (shown?.orderId === orderId ? undefined : shown));
    setReadAttempt((n) => n + 1);
  };

  // The server knows of a refund this screen does not: show what is left now.
  const reloadOrder = () => {
    orderClient
      .getOrderDetail({ orderId: String(orderId) })
      .then((res) => {
        if (res.order && trade.current() && sentFor.current === undefined) applyDetail(res.order);
      })
      .catch(() => {
        // The refusal stays on screen, and the server checks the next try again.
      });
  };

  const askToConfirm = () => {
    if (cashPart === null) return;
    confirmedFor.current = trade.current;
    setRefusal(undefined);
    if (refundTotal <= 0) {
      toast.error(t('refund.errors.totalUnknown'));
      return;
    }
    setAsked({ orderId, amount: refundTotal, cashPart });
    setConfirm(true);
  };

  const submitAsked = () => {
    if (!asked || asked.orderId !== orderId || waiting) return;
    void submit({
      key: keyFor(orderId),
      amount: asked.amount,
      cash: cashOf(asked),
      ...(reasonLists ? choicePayload(choice) : { reason }),
    });
  };

  const submit = async (refund: SentRefund, retry = false) => {
    // A double refund pays the customer twice, so the second click must be a
    // no-op rather than a second request.
    if (refundingRef.current || giftRefundRefused || !orderId) return;
    const { key, cash: cashAmount, ...details } = refund;
    let dispatched = false;
    const found: { earlier?: SentRefund; settled?: boolean } = {};
    refundingRef.current = true;
    sentFor.current = orderId;
    setBusy(true);
    try {
      await trade.run(async ({ businessId, settle, check }) => {
        if (!confirmedFor.current() || (order && (order.id !== orderId ||
            (order.ownerId !== undefined && order.ownerId !== businessId)))) throw new DrawerTradeError();
        await processRefund({
          ...details,
          orderId,
          cashPart: cashAmount,
          refundOrder: payload => settle(async () => {
            // Only one tab sends at a time, so what another one sent is stored by now.
            const kept = readSentRefund(orderId, businessId);
            if (kept && kept.key !== key) {
              found.earlier = kept;
              throw new DrawerTradeError();
            }
            // Another tab had the answer to this refund, and the order may have moved on since.
            if (retry && !kept) {
              found.settled = true;
              throw new DrawerTradeError();
            }
            if (!kept && !keepSentRefund(orderId, businessId, refund)) {
              throw new TranslatableError('The refund could not be stored before sending.', 'refund.errors.notStored');
            }
            dispatched = true;
            try {
              const response = await orderRefundClient.processRefund(payload, {
                headers: { [BUSINESS_ID_HEADER]: businessId, 'Idempotency-Key': key },
              });
              if (validateProcessRefundResponse(response).length || !response.refundId ||
                  !/^[1-9]\d{0,18}$/.test(response.refundId) ||
                  BigInt(response.refundId) > 9223372036854775807n || !response.message?.trim()) {
                throw new Error('Invalid refund acknowledgement');
              }
            } catch (error) {
              if (error instanceof RequestValidationError ||
                  (error instanceof ApiError && error.statusCode >= 400 && error.statusCode < 500 &&
                    !isRetryableTransportError(error))) dispatched = false;
              // Any refusal answers the first try. A repeat is answered only by one that
              // knows the key was never recorded. Forgotten before another tab may send.
              if (!dispatched && (!retry || refusalOf(error))) forgetSentRefund(orderId, businessId, key);
              throw error;
            }
          }),
          recordCashRefund: (value, id) => {
            check();
            recordCashRefund(value, id);
          },
        });
        forgetSentRefund(orderId, businessId, key);
        check();
      });
      if (!trade.current()) return;
      sentFor.current = undefined;
      setUnanswered(undefined);
      toast.success(t('refund.processed'));
      setConfirm(false);
      navigate('/receipts');
    } catch (error) {
      if (!dispatched) sentFor.current = undefined;
      const refusedAs = refusalOf(error);
      if (found.settled) {
        setUnanswered(undefined);
        refundKey.current = { key: '' };
        readOrderAgain();
      } else if (dispatched || found.earlier) {
        // A lost acknowledgement can still mean money moved: only the same key may retry.
        setUnanswered({ orderId, refund: found.earlier ?? refund });
        setConfirm(false);
        // What was read before does not say whether this refund arrived.
        readOrderAgain();
      } else if (trade.current() && refusedAs === 'giftCard') {
        setConfirm(false);
        setUnanswered(undefined);
        setRefusedOrderId(orderId);
      } else if (trade.current() && refusedAs && refusedAs !== 'giftCard') {
        setConfirm(false);
        setUnanswered(undefined);
        setRefusal({ orderId, kind: refusedAs });
        if (refusedAs !== 'register' && refusedAs !== 'noRefunds') reloadOrder();
      } else if (trade.current()) {
        toast.error(errorText(error, t, 'refund.failed'));
      }
    } finally {
      refundingRef.current = false;
      setBusy(false);
    }
  };

  const reasonLabels: Record<(typeof REASONS)[number]['key'], string> = {
    customerComplaint: t('refund.reasons.customerComplaint'),
    wrongItem: t('refund.reasons.wrongItem'),
    qualityIssue: t('refund.reasons.qualityIssue'),
    serviceDelay: t('refund.reasons.serviceDelay'),
    managerDecision: t('refund.reasons.managerDecision'),
    other: t('refund.reasons.other'),
  };
  const refusalTexts = {
    register: t('refund.errors.registerRequired'),
    cashLeft: t('refund.errors.cashLeft'),
    tooMuch: t('refund.errors.tooMuch'),
    cashPart: t('refund.errors.cashPart'),
    notPaid: t('refund.notPaid'),
    onAccount: t('refund.onAccount'),
    noRefunds: t('pinSettings.noRefunds'),
  };
  const problemText = (typed: TypedMoney, otherwise: string): string => {
    if (!('problem' in typed) || typed.problem === 'amount') return otherwise;
    if (typed.problem === 'separators') return t('refund.errors.separators');
    return typed.problem === 'twoWays' ? t('refund.errors.twoWays') : t('refund.errors.decimals');
  };
  const subtitle = orderId ? t('orders.orderNumber', { number: orderId }) : t('pos.order.title');

  if (!canRefund) {
    return (
      <ScreenLayout title={t('refund.title')} subtitle={subtitle}>
        <ManagerRequired action={t('refund.managerAction')} />
      </ScreenLayout>
    );
  }

  // Sending it again needs no order: the server knows this refund by its key.
  if (waiting) {
    return (
      <ScreenLayout title={t('refund.title')} subtitle={subtitle}>
        <div className="p-5 max-w-xl space-y-5">
          <p role="alert" className="text-destructive font-medium">{t('refund.unconfirmed')}</p>
          <div className="space-y-1">
            <p className="text-xs text-pos-muted">{t('refund.sent')}</p>
            <p className="font-semibold text-pos-text">
              {t('refund.confirmParts', { cash: money(waiting.cash), other: money(waiting.amount - waiting.cash) })}
            </p>
          </div>
          {read?.refunded !== undefined && (
            <p className="text-sm text-pos-text">{t('refund.alreadyRefunded', { amount: money(read.refunded) })}</p>
          )}
          <button
            type="button"
            disabled={busy}
            onClick={() => { confirmedFor.current = trade.current; void submit(waiting, true); }}
            className="w-full h-12 rounded-xl bg-pos-card border border-pos-border text-pos-text font-semibold disabled:opacity-50"
          >
            {busy ? t('refund.refunding') : t('refund.retrySame')}
          </button>
        </div>
      </ScreenLayout>
    );
  }

  const blocked = read && refundRefusal(read);
  if (!read || blocked) {
    const unread = unreadOrder && unreadOrder.orderId === orderId ? unreadOrder.why : undefined;
    const unreadTexts = {
      connection: t('refund.orderUnread'),
      denied: t('refund.orderDenied'),
      missing: t('refund.orderMissing'),
    };
    const blockedTexts = {
      notPaid: t('refund.notPaid'),
      onAccount: t('refund.onAccount'),
      reversed: t('refund.reversed'),
    };
    const why = blocked ? blockedTexts[blocked] : !onServer ? t('refund.errors.selectOrder') : unread && unreadTexts[unread];
    return (
      <ScreenLayout title={t('refund.title')} subtitle={subtitle}>
        <div className="p-5 max-w-xl space-y-5">
          {why ? (
            <p role="alert" className="font-medium text-destructive">{why}</p>
          ) : (
            <p role="status" className="text-pos-muted">{t('refund.loadingOrder')}</p>
          )}
          {!read && unread && unread !== 'missing' && (
            <button
              type="button"
              onClick={readOrderAgain}
              className="w-full h-12 rounded-xl bg-pos-card border border-pos-border text-pos-text font-semibold"
            >
              {t('refund.readAgain')}
            </button>
          )}
        </div>
      </ScreenLayout>
    );
  }

  return (
    <ScreenLayout title={t('refund.title')} subtitle={subtitle}>
      <div className="p-5 max-w-xl space-y-5">
        <div className="grid grid-cols-2 gap-2">
          <button
            onClick={() => setFullRefund(true)}
            disabled={busy}
            className={`h-14 rounded-lg font-semibold disabled:opacity-50 ${
              fullRefund ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
            }`}
          >
            {t('refund.full')}
          </button>
          <button
            onClick={() => setFullRefund(false)}
            disabled={busy}
            className={`h-14 rounded-lg font-semibold disabled:opacity-50 ${
              !fullRefund ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
            }`}
          >
            {t('refund.partial')}
          </button>
        </div>
        {!fullRefund && (
          <div className="space-y-1">
            <label htmlFor="refund-amount" className="text-xs text-pos-muted">{t('refund.amount')}</label>
            <input
              id="refund-amount"
              type="text"
              inputMode="decimal"
              dir="ltr"
              autoComplete="off"
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
              disabled={busy}
              placeholder="0.00"
              aria-describedby="refund-amount-read"
              aria-invalid={amount !== '' && typedTotal <= 0}
              className="w-full h-12 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none focus:border-white/25 disabled:opacity-50"
            />
            <ReadAs id="refund-amount-read" typed={amount} value={typedTotal || null} unit={currency} />
            {amount !== '' && typedTotal <= 0 && (
              <p className="text-xs text-destructive">
                {problemText(typedAmount, t('refund.errors.amountRequired'))}
              </p>
            )}
          </div>
        )}
        {reasonLists ? (
          <ReasonPicker kind="refund" value={choice} onChange={setChoice} disabled={busy} />
        ) : (
          <div className="space-y-1">
            <label className="text-xs text-pos-muted">{t('refund.reason')}</label>
            <select
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              disabled={busy}
              className="w-full h-12 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none disabled:opacity-50"
            >
              {REASONS.map((r) => (
                <option key={r.value} value={r.value}>
                  {reasonLabels[r.key]}
                </option>
              ))}
            </select>
          </div>
        )}
        {cash.kind === 'other' && (
          <div className="space-y-1">
            <p className="text-xs text-pos-muted">{t('refund.method')}</p>
            <p className="font-semibold text-pos-text">{t('refund.cardOther')}</p>
            <p className="text-[11px] text-pos-muted">{t('refund.noCashLeft')}</p>
          </div>
        )}
        {cash.kind === 'pick' && (<div className="space-y-1">
          <label className="text-xs text-pos-muted">{t('refund.method')}</label>
          <div className="grid grid-cols-2 gap-2">
            <button
              type="button"
              onClick={() => setPicked({ orderId, method: 'cash' })}
              disabled={busy}
              className={`h-12 rounded-lg font-semibold disabled:opacity-50 ${
                refundMethod === 'cash' ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
              }`}
            >
              {t('shared.paymentMethod.cash')}
            </button>
            <button
              type="button"
              onClick={() => setPicked({ orderId, method: 'other' })}
              disabled={busy}
              className={`h-12 rounded-lg font-semibold disabled:opacity-50 ${
                refundMethod === 'other' ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
              }`}
            >
              {t('refund.cardOther')}
            </button>
          </div>
          {refundMethod === 'other' && (
            <p className="text-[11px] text-pos-muted">
              {t('refund.nonCashHint')}
            </p>
          )}
        </div>)}
        {limit !== null && (
          <div className="space-y-1">
            <label htmlFor="refund-cash-part" className="text-xs text-pos-muted">
              {t('refund.cashPart')}
            </label>
            <input
              id="refund-cash-part"
              type="text"
              inputMode="decimal"
              dir="ltr"
              autoComplete="off"
              value={cashInput}
              onChange={(e) => setTypedCash({ orderId, full: fullRefund, value: e.target.value })}
              disabled={busy}
              aria-describedby="refund-cash-part-read refund-cash-part-hint"
              aria-invalid={cashInput !== '' && cashPart === null}
              className="w-full h-12 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none focus:border-white/25 disabled:opacity-50"
            />
            <ReadAs
              id="refund-cash-part-read"
              typed={cashInput}
              value={'value' in typedCashPart ? typedCashPart.value : null}
              unit={currency}
            />
            <p id="refund-cash-part-hint" className="text-[11px] text-pos-muted">
              {t('refund.cashPartHint', { left: money(mostCash ?? limit) })}
            </p>
            {cashInput !== '' && cashPart === null && (
              <p className="text-xs text-destructive">{problemText(typedCashPart, t('refund.errors.cashPart'))}</p>
            )}
          </div>
        )}
        {giftRefundRefused && (
          <p role="alert" className="text-sm font-medium text-destructive">
            {t('refund.giftCardUnavailable')}
          </p>
        )}
        {refused && (
          <p role="alert" className="text-sm font-medium text-destructive">
            {refusalTexts[refused]}
          </p>
        )}
        {nothingLeft ? (
          <p className="text-sm text-pos-muted">{t('refund.nothingLeft')}</p>
        ) : !!read.refunded && (
          <p className="text-sm text-pos-muted">{t('refund.alreadyRefunded', { amount: money(read.refunded) })}</p>
        )}
        <button
          onClick={askToConfirm}
          disabled={giftRefundRefused || busy || nothingLeft || (!fullRefund && typedTotal <= 0) || cashPart === null || (reasonLists && !choiceReady(choice))}
          className="w-full h-14 rounded-xl bg-destructive text-white font-bold text-base disabled:opacity-50"
        >
          {fullRefund
            ? t('refund.issueFull')
            : t('refund.issueAmount', { amount: money(typedTotal) })}
        </button>
      </div>
      <ConfirmModal
        open={confirm}
        title={t('refund.confirmTitle')}
        message={
          asked
            ? `${t('refund.confirmParts', {
                cash: money(cashOf(asked)),
                other: money(asked.amount - cashOf(asked)),
              })} ${t('refund.confirmMessage')}`
            : undefined
        }
        confirmText={busy ? t('refund.refunding') : t('refund.confirm')}
        pending={busy}
        danger
        onCancel={() => {
          if (refundingRef.current) return;
          setConfirm(false);
        }}
        onConfirm={submitAsked}
      />
    </ScreenLayout>
  );
};

export default RefundScreen;
