import { useOrderTrade } from '../orders/useOrderTrade';
import { OrderTotalChangedError, sameTotal } from '../orders/orderTotal';
import { DrawerTradeError } from '../close-session/drawerTrade';
import { chargeFailed, showPaymentError } from './paymentFailure';
import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useLocation, useNavigate, useParams } from 'react-router-dom';
import { toast } from 'sonner';
import { Loader2 } from 'lucide-react';
import ScreenLayout from '../../layouts/ScreenLayout';
import OrderNotes from '../../shared/components/OrderNotes';
import PaymentMethodTile from '../../shared/components/PaymentMethodTile';
import { formatCurrency } from '../../shared/utils/format';
import { nextAmountPart, parseAmountParts, partsMakeTotal } from './amountParts';
import type { PaymentEntry, PaymentMethod } from '../../shared/types/pos';
import type { Order, OrderItem } from '@voxire/voxie/pos/orders/v1/types';
import { OrderServiceClient } from '@voxire/voxie/pos/orders/v1/client';
import { OrderPaymentServiceClient } from '@voxire/voxie/pos/orders/payments/v1/client';
import { type GiftScope, captureGiftScope, giftScope, GiftOrderUnconfirmed, hasPendingGift, priorGift, settleGift } from './giftSettlement';
import { useGiftVerification } from './useGiftVerification';
import { cashPart, finalizeMultiPayment } from './multiPaymentWorkflow';
import { parseSplitTicketsRouteState } from './splitBillWorkflow';
import { isRetryableTransportError } from '../../shared/utils/errorClassify';
import { useOrderDiscountStore } from '../../shared/stores/orderDiscountStore';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useSettingsStore } from '../../shared/stores/settingsStore';
import { useReceiptsStore } from '../../shared/stores/receiptsStore';
import { buildReceiptFromOrder } from '../receipts/orderReceipt';
import { isCounterTicketOrder } from '../rennili/counterTicket';
import { parseOrderNotes } from '../../shared/utils/orderNotes';
import { isOrderFinalized } from '../../shared/utils/orderStatus';
import type { OrderStatus } from '../../shared/types/pos';

const orderClient = createOneKitClient(OrderServiceClient, 'pos');
const orderPaymentClient = createOneKitClient(OrderPaymentServiceClient, 'pos');

function lineTotal(item: OrderItem): number {
  return item.total || (item.unitPrice ?? 0) * (item.quantity ?? 0);
}

/** Settled orders ('completed' is a legacy server value) must never be re-charged. */
function isSettled(status: string | undefined): boolean {
  return isOrderFinalized((status ?? '') as OrderStatus) || status === 'completed';
}

const METHOD_LABEL_KEY: Record<PaymentMethod, string> = {
  cash: 'payment.method.cash',
  card: 'payment.method.card',
  gift_card: 'payment.method.giftCard',
  other: 'payment.method.other',
  on_account: 'payment.method.onAccount',
};

const MultiPaymentScreen: React.FC = () => {
  const { t } = useTranslation();
  const { orderId } = useParams<{ orderId: string }>();
  const trade = useOrderTrade('ticket', orderId);
  const loadedFor = useRef<() => boolean>(() => false);
  const navigate = useNavigate();
  const location = useLocation();
  const splitQueue = useMemo(
    () => parseSplitTicketsRouteState(location?.state),
    [location?.state],
  );
  const amountParts = useMemo(() => parseAmountParts(location?.state), [location?.state]);
  // MultiPayment pays a PERSISTED order (route /payment/:orderId), so totals
  // come from that order — never the live cart, which is unrelated.
  const [order, setOrder] = useState<Order | null>(null);
  const [loadingOrder, setLoadingOrder] = useState(true);
  const [orderError, setOrderError] = useState<string | null>(null);
  const [payments, setPayments] = useState<PaymentEntry[]>([]);
  const [method, setMethod] = useState<PaymentMethod>('cash');
  const [amount, setAmount] = useState('');
  const gift = useGiftVerification();
  const { code: giftCardCode, checking: verifyingCard, card: verifiedCard } = gift;
  const loadedScope = useRef<GiftScope | null>(null);
  const [busy, setBusy] = useState(false);
  const discountSending = useOrderDiscountStore((s) => s.sending);
  // Same reason as the checkout screen: `busy` disables the button on the next
  // render only, so a second tap in the same tick would charge twice.
  const finalizing = useRef(false);
  // A charge that got no answer may have gone through. The same payment keeps its
  // key, so the server repeats that answer instead of refusing a paid order.
  const unanswered = useRef<{ body: string; key: string } | null>(null);
  const tablesEnabled = useSettingsStore((s) => s.features.tables);
  const addReceipt = useReceiptsStore((s) => s.add);
  const recordSplitCash = useCashDrawerStore((s) => s.recordSplitCash);

  const loadOrder = useCallback(async (canApply: () => boolean = () => true): Promise<void> => {
    const id = Number(orderId);
    setLoadingOrder(true);
    setOrderError(null);

    if (!Number.isInteger(id) || id <= 0) {
      if (canApply()) {
        setOrder(null);
        setOrderError(t('payment.multi.invalidLink'));
        setLoadingOrder(false);
      }
      return;
    }

    try {
      const scope = captureGiftScope();
      const res = await orderClient.getOrderDetail({ orderId: String(id) });
      const order = res.order ?? null;
      if (canApply()) {
        loadedScope.current = scope;
        loadedFor.current = trade.current;
        setOrder(order);
        setOrderError(order ? null : t('payment.multi.emptyResponse'));
      }
    } catch (error) {
      const message =
        error instanceof Error ? error.message : t('payment.multi.loadFailed');
      if (canApply()) {
        setOrder(null);
        setOrderError(message);
        toast.error(message);
      }
    } finally {
      if (canApply()) setLoadingOrder(false);
    }
  }, [orderId, t]);

  useEffect(() => {
    let active = true;
    void loadOrder(() => active);
    return () => {
      active = false;
      loadedScope.current = null;
    };
  }, [loadOrder]);

  const subtotal = order?.subtotal ?? 0;
  const tax = order?.taxAmount ?? 0;
  const hasGift = payments.some((p) => p.method === 'gift_card');
  const recoveringGift = (method === 'gift_card' || hasGift) && hasPendingGift(orderId);
  const settled = isSettled(order?.status) && !(recoveringGift && hasGift && order?.status === 'paid');
  // No tip here, as on the Payment screen: the payment contract has no field for
  // one, so the server would refuse it or store it as change.
  const total = order?.total ?? 0;
  const paid = payments.reduce((sum, p) => sum + p.amount, 0);
  const remaining = useMemo(() => Math.max(0, total - paid), [total, paid]);

  // Saving the order can change its total, and then the parts typed before no longer make it.
  const partsFit = amountParts !== null && order !== null && partsMakeTotal(amountParts, order.total ?? 0);
  const part = partsFit ? nextAmountPart(amountParts, payments, remaining) : null;
  const due = part?.amount ?? remaining;

  const verifyGiftCard = async () => {
    try {
      if (!loadedScope.current) throw new GiftOrderUnconfirmed();
      const next = await gift.verify(loadedScope.current);
      if (next === undefined) return;
      if (!next) {
        toast.error(t('payment.giftCard.notFound'));
        return;
      }
      if (recoveringGift) return;
      if (!next.active) {
        toast.error(t('payment.giftCard.inactive'));
      } else if (next.balance <= 0) {
        toast.error(t('payment.giftCard.zeroBalance'));
      }
    } catch (error) {
      toast.error(t(error instanceof GiftOrderUnconfirmed ? 'payment.giftCard.verifyFailed' : 'payment.giftCard.notFound'));
    }
  };

  const addPayment = () => {
    const value = Math.min(Number(amount || due), remaining);
    if (!Number.isFinite(value) || value <= 0) return;
    if (method === 'gift_card') {
      if (!verifiedCard || !gift.isCurrent() || (!recoveringGift && !verifiedCard.active)) {
        toast.error(t('payment.giftCard.verifyFirst'));
        return;
      }
      try {
        giftScope(verifiedCard.scope);
      } catch {
        gift.edit(giftCardCode);
        toast.error(t('payment.giftCard.verifyFailed'));
        return;
      }
      const alreadyQueued = payments
        .filter((p) => p.method === 'gift_card' && p.reference === verifiedCard.code)
        .reduce((sum, p) => sum + p.amount, 0);
      const availableOnCard = Math.max(0, verifiedCard.balance - alreadyQueued);
      if (!recoveringGift && availableOnCard <= 0) {
        toast.error(t('payment.giftCard.noBalanceLeft'));
        return;
      }
      const applied = recoveringGift ? value : Math.min(value, availableOnCard);
      if (!Number.isFinite(applied) || applied <= 0) return;
      setPayments((prev) => [
        ...prev,
        {
          id: 'p_' + Math.random().toString(36).slice(2, 8),
          method,
          amount: applied,
          reference: verifiedCard.code,
          part: part?.n,
          createdAt: new Date().toISOString(),
        },
      ]);
      setAmount('');
      return;
    }
    setPayments((prev) => [
      ...prev,
      {
        id: 'p_' + Math.random().toString(36).slice(2, 8),
        method,
        amount: value,
        part: part?.n,
        createdAt: new Date().toISOString(),
      },
    ]);
    setAmount('');
  };

  const removePayment = (id: string) => setPayments((prev) => prev.filter((p) => p.id !== id));

  const finalize = async () => {
    if (order && settled) {
      const status = order.status ?? '';
      toast.error(
        t('payment.multi.alreadySettled', {
          id: order.orderNumber || order.id,
          status: t(`payment.orderStatus.${status}`, { defaultValue: status }),
        }),
      );
      return;
    }
    if (paid + 0.001 < total) {
      toast.error(t('payment.multi.notCovered'));
      return;
    }
    if (paid > total + 0.001) {
      toast.error(t('payment.multi.exceeds'));
      return;
    }
    if (finalizing.current || discountSending) return;
    finalizing.current = true;
    setBusy(true);
    let giftPaid = false;
    let charged = false;
    try {
      if (hasGift) {
        if (!loadedScope.current) throw new GiftOrderUnconfirmed();
        giftScope(loadedScope.current);
      }
      const scope = loadedScope.current;
      const replayed = await trade.run(async ({ businessId, detail, settle, check, sessionId, locationId, write }) => {
        if (!orderId || !order || !loadedFor.current() || order.id !== orderId) throw new DrawerTradeError();
        const prior = hasGift && scope
          ? await priorGift(orderId, scope, sessionId, locationId, recoveringGift,
              () => write(options => orderClient.getOrderDetail({ orderId }, options)).then(res => res.order))
          : undefined;
        if (prior?.replay && scope) {
          await settleGift(orderId, payments, { scope, drawer: prior.replay, replayOnly: true }, async post => {
            check();
            await post();
          }).catch((error: unknown) => { throw chargeFailed(error); });
          giftPaid = true;
          return true;
        }
        // Read again: another till may have changed the order since this screen opened.
        const saved = await detail(Number(orderId), prior?.order);
        if (!sameTotal(saved.total ?? 0, total)) {
          setOrder(saved);
          throw new OrderTotalChangedError();
        }
        if (hasGift && scope) giftScope(scope);
        await finalizeMultiPayment({
          orderId,
          payments,
          gift: hasGift && scope ? {
            scope,
            drawer: { sessionId, orderSessionId: saved.sessionId ?? '0', expectedProof: prior?.proof ?? null },
          } : undefined,
          settle: post => settle(async () => {
            await post();
            charged = true;
            giftPaid = hasGift;
          }),
          chargeOrder: async ({ idempotencyKey, ...payload }) => {
            const body = JSON.stringify(payload);
            const key = unanswered.current?.body === body ? unanswered.current.key : idempotencyKey;
            unanswered.current = { body, key };
            try {
              await orderPaymentClient.processPayment(payload, {
                headers: { [BUSINESS_ID_HEADER]: businessId, 'Idempotency-Key': key },
              });
              unanswered.current = null;
            } catch (error) {
              if (!isRetryableTransportError(error)) unanswered.current = null;
              throw error;
            }
          },
        });
        recordSplitCash(cashPart(payments), orderId);
      });
      if (!trade.current() || scope !== loadedScope.current) return;
      if (giftPaid) setOrder((prior) => prior && { ...prior, status: 'paid' });
      if (replayed) {
        toast.success(t('payment.multi.paymentComplete'));
        return;
      }
      const nextSplitIndex =
        splitQueue && splitQueue.splitIndex + 1 < splitQueue.splitTickets.length
          ? splitQueue.splitIndex + 1
          : null;
      if (splitQueue && nextSplitIndex !== null) {
        const nextOrderId = splitQueue.splitTickets[nextSplitIndex];
        setPayments([]);
        setAmount('');
        gift.edit('');
        toast.success(
          t('payment.multi.ticketPaidNext', {
            paid: splitQueue.splitIndex + 1,
            total: splitQueue.splitTickets.length,
            next: nextSplitIndex + 1,
          }),
        );
        navigate(`/payment/${nextOrderId}`, {
          replace: true,
          state: {
            splitTickets: splitQueue.splitTickets,
            splitIndex: nextSplitIndex,
          },
        });
        return;
      }

      toast.success(
        splitQueue ? t('payment.multi.allSplitPaid') : t('payment.multi.paymentComplete'),
      );
      // A counter customer is still at the till: show the order placed screen,
      // which opens the Rennili ticket and prints it with the QR.
      const tableId = tablesEnabled ? Number(order?.tableId) || null : null;
      if (order?.id && isCounterTicketOrder(order.type ?? '', tableId)) {
        const printedAt = new Date().toISOString();
        addReceipt({
          ...buildReceiptFromOrder(order),
          total,
          printedAt,
          payments: payments.map((entry) =>
            entry.method === 'gift_card' ? { ...entry, reference: undefined } : entry,
          ),
          // `order` was read before this payment.
          paymentStatus: 'paid',
          counterTicketOrderId: String(order.id),
        });
        navigate('/receipt');
      } else {
        navigate('/receipts');
      }
    } catch (error) {
      if (!trade.current()) return;
      if (giftPaid) {
        setOrder((prior) => prior && { ...prior, status: 'paid' });
        toast.success(t('payment.multi.paymentComplete'));
        return;
      }
      if (error instanceof GiftOrderUnconfirmed) toast.error(t('payment.multi.reopenHint'));
      else showPaymentError(error, t, { charged, orderId, methods: payments.map((entry) => entry.method) });
    } finally {
      setBusy(false);
      finalizing.current = false;
    }
  };

  if (loadingOrder) {
    return (
      <ScreenLayout
        title={t('payment.title')}
        subtitle={t('payment.orderRef', { id: orderId ?? '' })}
      >
        <div className="flex justify-center py-16">
          <Loader2 className="w-7 h-7 animate-spin text-pos-muted" />
        </div>
      </ScreenLayout>
    );
  }

  if (!order) {
    return (
      <ScreenLayout
        title={t('payment.title')}
        subtitle={t('payment.orderRef', { id: orderId ?? '' })}
      >
        <div className="p-5 space-y-4">
          <div className="rounded-xl border border-pos-border bg-pos-card p-4">
            <p className="text-sm font-semibold text-pos-text">
              {t('payment.multi.couldNotLoad')}
            </p>
            <p className="mt-1 text-sm text-pos-muted">
              {orderError ?? t('payment.multi.reopenHint')}
            </p>
            <div className="mt-4 flex flex-wrap gap-2">
              <button
                type="button"
                onClick={() => void loadOrder()}
                className="h-10 px-4 rounded-lg bg-pos-text text-pos-bg text-sm font-bold"
              >
                {t('payment.multi.tryAgain')}
              </button>
              <button
                type="button"
                onClick={() => navigate('/orders')}
                className="h-10 px-4 rounded-lg bg-white/8 text-pos-text text-sm font-bold hover:bg-white/12"
              >
                {t('payment.multi.backToOrders')}
              </button>
            </div>
          </div>
        </div>
      </ScreenLayout>
    );
  }

  return (
    <ScreenLayout
      title={t('payment.title')}
      subtitle={
        splitQueue
          ? t('payment.multi.splitSubtitle', {
              index: splitQueue.splitIndex + 1,
              total: splitQueue.splitTickets.length,
              id: orderId ?? '',
            })
          : t('payment.orderRef', { id: orderId ?? '' })
      }
    >
      {splitQueue && (
        <div className="px-5 pt-5">
          <div className="rounded-xl border border-pos-border bg-pos-card p-3 flex flex-wrap items-center justify-between gap-2">
            <span className="text-xs font-semibold text-pos-text">
              {t('payment.multi.payingSplit', {
                index: splitQueue.splitIndex + 1,
                total: splitQueue.splitTickets.length,
              })}
            </span>
            <div className="flex flex-wrap gap-1.5">
              {splitQueue.splitTickets.map((ticketId, idx) => (
                <button
                  key={ticketId}
                  type="button"
                  onClick={() => {
                    if (idx === splitQueue.splitIndex) return;
                    gift.edit('');
                    setPayments([]);
                    setAmount('');
                    navigate(`/payment/${ticketId}`, {
                      replace: true,
                      state: { splitTickets: splitQueue.splitTickets, splitIndex: idx },
                    });
                  }}
                  className={`px-2.5 py-1 rounded-lg text-xs font-semibold transition-colors ${
                    idx === splitQueue.splitIndex
                      ? 'bg-pos-text text-pos-bg'
                      : 'bg-white/8 text-pos-muted hover:text-pos-text'
                  }`}
                >
                  {t('payment.multi.ticket', { n: idx + 1 })}
                </button>
              ))}
              <button
                type="button"
                onClick={() => navigate('/orders')}
                className="px-2.5 py-1 rounded-lg text-xs font-semibold bg-white/8 text-pos-muted hover:text-pos-text"
              >
                {t('payment.multi.allOrders')}
              </button>
            </div>
          </div>
        </div>
      )}
      <div className="w-full p-5 grid grid-cols-1 lg:grid-cols-2 gap-5">
        <div className="space-y-5">
          <div className="rounded-xl bg-pos-card border border-pos-border p-4">
            <div className="flex items-center justify-between gap-3 mb-3">
              <div>
                <p className="text-sm font-bold text-pos-text">
                  {t('payment.multi.itemsPurchased')}
                </p>
                <p className="text-[11px] text-pos-muted">
                  {t('payment.multi.lineCount', { count: (order.items ?? []).length })}
                </p>
              </div>
              <span className="text-xs text-pos-muted">#{order.orderNumber || order.id}</span>
            </div>
            <OrderNotes {...parseOrderNotes(order.notes)} className="mb-3" />
            {(order.items ?? []).length > 0 ? (
              <ul className="space-y-2">
                {(order.items ?? []).map((item) => (
                  <li
                    key={item.id || `${item.name}-${item.quantity}-${item.unitPrice}`}
                    className="rounded-lg bg-white/6 border border-pos-border p-3"
                  >
                    <div className="flex items-start justify-between gap-3">
                      <div className="min-w-0">
                        <p className="text-sm font-semibold text-pos-text truncate">
                          {item.quantity}x {item.name}
                        </p>
                        <p className="text-[11px] text-pos-muted">
                          {t('payment.multi.each', { price: formatCurrency(item.unitPrice ?? 0) })}
                          {item.sku ? ` · ${item.sku}` : ''}
                        </p>
                        {item.notes && (
                          <p className="text-[11px] italic text-pos-muted mt-1">
                            {t('payment.multi.note', { note: item.notes })}
                          </p>
                        )}
                      </div>
                      <span className="text-sm font-bold text-pos-text shrink-0">
                        {formatCurrency(lineTotal(item))}
                      </span>
                    </div>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="rounded-lg bg-white/6 border border-pos-border p-3 text-sm text-pos-muted">
                {t('payment.multi.noItems')}
              </p>
            )}
          </div>

          <div className="rounded-xl bg-pos-card border border-pos-border p-4">
            <div className="flex justify-between text-sm text-pos-muted">
              <span>{t('payment.summary.subtotal')}</span>
              <span>{formatCurrency(subtotal)}</span>
            </div>
            <div className="flex justify-between text-sm text-pos-muted">
              <span>{t('payment.summary.tax')}</span>
              <span>{formatCurrency(tax)}</span>
            </div>
            <div className="flex justify-between pt-2 mt-2 border-t border-pos-border">
              <span className="text-base font-bold text-pos-text">{t('payment.summary.total')}</span>
              <span className="text-base font-bold text-pos-text">{formatCurrency(total)}</span>
            </div>
            <div className="flex justify-between text-sm text-emerald-300">
              <span>{t('payment.summary.paid')}</span>
              <span>{formatCurrency(paid)}</span>
            </div>
            <div className="flex justify-between text-base font-bold text-amber-300 pt-1">
              <span>{t('payment.summary.remaining')}</span>
              <span>{formatCurrency(remaining)}</span>
            </div>
          </div>
        </div>

        <div className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            {(['cash', 'card', 'gift_card', 'other'] as PaymentMethod[]).map((m) => (
              <PaymentMethodTile
                key={m}
                method={m}
                label={t(METHOD_LABEL_KEY[m])}
                active={method === m}
                onClick={() => setMethod(m)}
              />
            ))}
          </div>
          {method === 'gift_card' && (
            <div className="space-y-2 rounded-xl bg-white/5 border border-pos-border p-3">
              <div className="flex gap-2">
                <input
                  value={giftCardCode}
                  disabled={busy}
                  onChange={(e) => gift.edit(e.target.value)}
                  placeholder={t('payment.giftCard.codePlaceholder')}
                  className="flex-1 h-11 px-3.5 rounded-lg bg-white/8 border border-pos-border text-sm font-mono text-pos-text outline-none focus:border-white/25"
                />
                <button
                  type="button"
                  onClick={() => void verifyGiftCard()}
                  disabled={busy || verifyingCard || !giftCardCode.trim()}
                  className="h-11 px-4 rounded-lg bg-white/10 hover:bg-white/20 text-pos-text text-xs font-semibold disabled:opacity-50"
                >
                  {verifyingCard ? t('payment.giftCard.checking') : t('payment.giftCard.verify')}
                </button>
              </div>
              {verifiedCard && (
                <p
                  className={`text-xs font-semibold ${
                    verifiedCard.active && verifiedCard.balance > 0
                      ? 'text-emerald-300'
                      : 'text-destructive'
                  }`}
                >
                  {verifiedCard.active
                    ? t('payment.giftCard.available', {
                        code: verifiedCard.code,
                        amount: formatCurrency(verifiedCard.balance),
                      })
                    : t('payment.giftCard.inactiveTag', { code: verifiedCard.code })}
                </p>
              )}
            </div>
          )}
          {part && amountParts && (
            <p role="status" className="text-sm font-semibold text-pos-text">
              {t('payment.multi.part', { n: part.n, total: amountParts.length, amount: formatCurrency(part.amount) })}
            </p>
          )}
          {amountParts && !partsFit && (
            <p role="alert" className="text-sm text-amber-300">
              {t('payment.multi.partsChanged', { total: formatCurrency(order.total ?? 0) })}
            </p>
          )}
          <div className="flex gap-2">
            <input
              type="number"
              inputMode="decimal"
              placeholder={due.toFixed(2)}
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
              className="flex-1 h-12 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none focus:border-white/25"
            />
            <button
              onClick={addPayment}
              className="h-12 px-5 rounded-lg bg-white/10 text-pos-text font-semibold hover:bg-white/20"
            >
              {t('payment.multi.addPayment')}
            </button>
          </div>
          <ul className="space-y-2">
            {payments.map((p) => (
              <li
                key={p.id}
                className="flex items-center justify-between p-3 rounded-lg bg-white/6 border border-pos-border"
              >
                <span className="text-sm text-pos-text">
                  {t(METHOD_LABEL_KEY[p.method])}
                  {p.reference ? ` (${p.reference})` : ''}
                </span>
                <span className="text-sm font-semibold text-pos-text">
                  {formatCurrency(p.amount)}
                </span>
                <button onClick={() => removePayment(p.id)} className="text-xs text-destructive">
                  {t('payment.multi.remove')}
                </button>
              </li>
            ))}
          </ul>
          <button
            onClick={finalize}
            disabled={busy || discountSending || remaining > 0.001 || settled}
            className="w-full h-14 rounded-xl bg-pos-text text-pos-bg font-bold disabled:opacity-50"
          >
            {busy
              ? t('payment.processing')
              : t('payment.multi.finalize', { amount: formatCurrency(total) })}
          </button>
        </div>
      </div>
    </ScreenLayout>
  );
};

export default MultiPaymentScreen;
