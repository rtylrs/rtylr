import { createOneKitClient } from '@voxire/api';
import { OrderServiceClient } from '@voxire/voxie/pos/orders/v1/client';
import { OrderSplitServiceClient } from '@voxire/voxie/pos/orders/splits/v1/client';
import React, { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useNavigate, useParams } from 'react-router-dom';
import { toast } from 'sonner';
import ScreenLayout from '../../layouts/ScreenLayout';
import { formatCurrency } from '../../shared/utils/format';
import { parseLocalizedAmount, sanitiseAmountInput } from '../../shared/utils/amount';
import { useCartStore } from '../../shared/stores/cartStore';
import { useOrderDiscountStore } from '../../shared/stores/orderDiscountStore';
import { useSettingsStore } from '../../shared/stores/settingsStore';
import { isoMinorUnits, useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { splitEvenly } from '../../shared/utils/orderCalc';
import { DrawerTradeError, UnansweredRequestError } from '../close-session/drawerTrade';
import { refusalText, TranslatableError } from '../../shared/utils/translatableError';
import { showPaymentError } from './paymentFailure';
import { useOrderTrade } from '../orders/useOrderTrade';
import { confirmOrderTotal } from '../orders/orderTotal';
import { closePaidCart, isPaidOrder, type PaidCart } from '../orders/paidCart';
import { PaidCartNotice } from '../orders/PaidCartNotice';
import { pendingGiftForMutation } from './giftSettlement';
import {
  buildOrderCompatPayload,
  buildResumeOrderPayload,
  createOrderCompat,
  persistResumedOrder,
  requiresCompatOrder,
} from '../orders/orderCompatWorkflow';
import { buildCreateOrderPayload } from './checkoutWorkflow';
import { resetAfterCheckout } from './checkoutState';
import { exactAmountParts, isTooFine } from './amountParts';
import {
  confirmSplitBillOrder,
  DiscountedSplitError,
  saveOrderToSplit,
} from './splitBillWorkflow';
import {
  findFailingCartItems,
  formatFailingItemNames,
  UnresolvedPriceError,
  type UnresolvedPricedItemIds,
} from './unresolvedPriceError';

const orderClient = createOneKitClient(OrderServiceClient, 'pos');
const orderSplitClient = createOneKitClient(OrderSplitServiceClient, 'pos');

type SplitMode = 'seat' | 'amount' | 'items';

const SplitBillScreen: React.FC = () => {
  const { orderId } = useParams<{ orderId: string }>();
  return <SplitTicket key={orderId} orderId={orderId} />;
};

const SplitTicket: React.FC<{ orderId?: string }> = ({ orderId }) => {
  const navigate = useNavigate();
  const { t, i18n } = useTranslation();
  const locale = i18n?.resolvedLanguage || i18n?.language || 'en';
  const items = useCartStore((s) => s.items);
  const total = useCartStore((s) => s.total());
  const serverOrderId = useCartStore((s) => s.serverOrderId);
  const clearCart = useCartStore((s) => s.clearCart);
  const newOrder = useCartStore((s) => s.newOrder);
  const removeItem = useCartStore((s) => s.removeItem);
  const customerId = useCartStore((s) => s.customerId);
  const customerName = useCartStore((s) => s.customerName);
  const orderType = useCartStore((s) => s.orderType);
  const tableId = useCartStore((s) => s.tableId);
  const notes = useCartStore((s) => s.notes);
  const kitchenNotes = useCartStore((s) => s.kitchenNotes);
  const trade = useOrderTrade();
  const tablesEnabled = useSettingsStore((s) => s.features.tables);
  const [mode, setMode] = useState<SplitMode>('seat');
  const [seats, setSeats] = useState(2);
  const [assignments, setAssignments] = useState<Record<string, number>>({});
  // Raw per-split inputs; empty entries fall back to the even split of the
  // CURRENT total so the fields never go stale after cart changes.
  const [amountInputs, setAmountInputs] = useState<string[]>([]);
  const [confirming, setConfirming] = useState(false);
  const discountSending = useOrderDiscountStore((s) => s.sending);
  const [paidCart, setPaidCart] = useState<PaidCart | null>(null);
  const [unresolvedPriceIds, setUnresolvedPriceIds] =
    useState<UnresolvedPricedItemIds | null>(null);

  const unresolvedCartItems = useMemo(
    () => (unresolvedPriceIds ? findFailingCartItems(items, unresolvedPriceIds) : []),
    [items, unresolvedPriceIds],
  );

  const evenSplit = total / seats;
  // Lira are paid without decimals, so an even split of whole lira stays whole.
  const whole = useTillCurrencyStore((s) => {
    const currency = s.drawerCurrency ?? s.currencies[0]?.code;
    return !!currency && isoMinorUnits(currency) === 0;
  });

  const amountSplits = useMemo(
    () =>
      amountInputs.length === seats
        ? amountInputs
        : splitEvenly(total, seats, whole).map((part) => part.toFixed(2)),
    [amountInputs, seats, total, whole],
  );

  const amounts = useMemo(
    // A number field hands over a plain decimal with a dot in every language,
    // where French would read 8.335 as 8335.
    () => amountSplits.map((raw) => (/^\d+\.\d+$/.test(raw) ? Number(raw) : parseLocalizedAmount(raw, locale))),
    [amountSplits, locale],
  );
  const amountSum = amounts.reduce((sum, amount) => sum + amount, 0);
  const amountMatchesTotal = total > 0 && Math.abs(amountSum - total) < 0.005;
  const amountParts = useMemo(() => exactAmountParts(total, amounts), [total, amounts]);
  const hasEmptyPart = amounts.some((amount) => amount <= 0);
  const usedSplits = new Set(items.map((item) => assignments[item.id] ?? 0)).size;
  const ready = mode === 'amount' ? amountParts !== null : usedSplits >= 2;
  const splitLabel = (n: number) => t(mode === 'seat' ? 'payment.split.seat' : 'payment.split.splitN', { n });

  const seatTotals = useMemo(() => {
    const result: number[] = Array.from({ length: seats }, () => 0);
    items.forEach((item) => {
      const seat = assignments[item.id] ?? 0;
      result[seat] = (result[seat] ?? 0) + item.price * item.quantity;
    });
    return result;
  }, [items, assignments, seats]);

  const setSplitCount = (n: number) => {
    setSeats(n);
    setAmountInputs([]);
  };

  const updateAmount = (idx: number, raw: string) => {
    const text = sanitiseAmountInput(raw, locale);
    setAmountInputs(amountSplits.map((v, i) => (i === idx ? text : v)));
  };

  const handleRemoveUnresolvedItems = (): void => {
    if (unresolvedCartItems.length === 0) return;
    const removedNames = formatFailingItemNames(unresolvedCartItems);
    for (const item of unresolvedCartItems) {
      removeItem(item.lineId);
    }
    setUnresolvedPriceIds(null);
    toast.success(
      removedNames
        ? t('payment.unresolved.removedNames', { names: removedNames })
        : t('payment.unresolved.removedGeneric'),
    );
  };

  const confirm = async (): Promise<void> => {
    if (confirming || discountSending || !ready) return;
    setConfirming(true);
    setUnresolvedPriceIds(null);
    try {
      const paid = await trade.run(async ({ sessionId, locationId, check, detail, saved, write, rememberOrder }) => {
        if (orderId && orderId !== 'current' &&
            (!/^[1-9]\d*$/.test(orderId) || !Number.isSafeInteger(Number(orderId)) ||
              (serverOrderId && String(serverOrderId) !== orderId))) throw new DrawerTradeError();
        const early = serverOrderId ? await saved(serverOrderId) : undefined;
        if (serverOrderId && early && isPaidOrder(early) && !pendingGiftForMutation(serverOrderId)) {
          return closePaidCart(early, check);
        }
        const known = (id: number) => (id === serverOrderId ? early : undefined);
        const input = {
          items, locationId, tableId: tablesEnabled ? tableId : null,
          orderType, customerId, customerName, notes, kitchenNotes,
        };
        let checkedId: number | undefined;
        const saving = {
          routeOrderId: orderId,
          serverOrderId,
          onOrderCreated: rememberOrder,
          createOrder: () => write(options => requiresCompatOrder(items)
            ? createOrderCompat(buildOrderCompatPayload({ ...input, sessionId, paymentMethod: 'cash' }), options)
            : orderClient.createOrder(buildCreateOrderPayload({ ...input, sessionId, method: 'cash' }), options)),
          persistExistingOrder: async (existingId: number) => {
            const order = await detail(existingId, known(existingId));
            const payload = buildResumeOrderPayload({
              ...input, orderId: existingId, locationId: Number(order.locationId ?? 0),
            });
            await write(options => persistResumedOrder(payload, options));
            confirmOrderTotal(await detail(existingId));
          },
        };
        // The parts of one order are charged together, so none can be paid
        // while another fails, and the server keeps one order and one total.
        if (mode === 'amount') {
          const id = await saveOrderToSplit(saving);
          check();
          resetAfterCheckout({ newOrder, clearCart });
          toast.success(t('payment.split.saved'));
          navigate(`/payment/${id}`, { state: { amountParts } });
          return null;
        }
        // Read again after saving: the discount and the items may be new.
        const read = async (id: number) => {
          const order = await detail(id);
          if ((order.discountAmount ?? 0) > 0) throw new DiscountedSplitError();
          checkedId = id;
          return order;
        };
        const result = await confirmSplitBillOrder({
          ...saving,
          seats,
          items,
          assignments,
          getOrderDetail: async id => ({ order: await read(id) }),
          splitOrder: async payload => {
            const id = Number(payload.orderId);
            if (checkedId !== id) await read(id);
            return write(options => orderSplitClient.splitOrder(payload, options));
          },
        });

        check();
        resetAfterCheckout({ newOrder, clearCart });
        toast.success(t('payment.split.done', { count: result.splitOrderIds.length }));
        navigate(`/payment/${result.splitOrderIds[0]}`, {
          state: { splitTickets: result.splitOrderIds, splitIndex: 0 },
        });
        return null;
      });
      if (!paid) return;
      setPaidCart(paid);
      if (paid.closed) {
        toast.success(t('payment.alreadyPaid.closed', { number: paid.number }));
        navigate('/', { replace: true });
      }
    } catch (error) {
      if (!trade.current()) return;
      if (error instanceof UnresolvedPriceError) {
        setUnresolvedPriceIds(error.ids);
        const failing = findFailingCartItems(items, error.ids);
        const names = formatFailingItemNames(failing);
        toast.error(
          names
            ? t('payment.unresolved.toastWithNames', { names })
            : t('payment.unresolved.toast'),
        );
      } else if (error instanceof TranslatableError && !(error instanceof UnansweredRequestError)) {
        showPaymentError(error, t, { orderId: serverOrderId });
      } else {
        toast.error(refusalText(error, t) ?? t('payment.split.failed'));
      }
    } finally {
      setConfirming(false);
    }
  };

  return (
    <ScreenLayout
      title={t('payment.splitPayment')}
      subtitle={
        orderId && orderId !== 'current'
          ? t('payment.orderRef', { id: orderId })
          : t('payment.split.currentOrder')
      }
    >
      <div className="p-5 space-y-5 max-w-5xl">
        <PaidCartNotice paid={paidCart} />
        {unresolvedCartItems.length > 0 && (
          <div
            role="alert"
            className="rounded-xl border border-amber-500/40 bg-amber-500/10 p-4 space-y-2.5"
          >
            <p className="text-sm font-semibold text-amber-200">
              {t('payment.unresolved.title')}
            </p>
            <p className="text-xs text-pos-muted">
              {unresolvedCartItems.length === 1
                ? t('payment.unresolved.bodyOne')
                : t('payment.unresolved.bodyMany')}
            </p>
            <ul className="list-disc ps-5 text-xs text-pos-text space-y-0.5">
              {unresolvedCartItems.map((item) => (
                <li key={item.lineId}>
                  {item.quantity}× {item.name}
                </li>
              ))}
            </ul>
            <button
              type="button"
              onClick={handleRemoveUnresolvedItems}
              className="py-2 px-4 rounded-lg bg-amber-400 text-black font-semibold text-xs hover:bg-amber-300 transition-colors"
            >
              {unresolvedCartItems.length === 1
                ? t('payment.unresolved.removeOne')
                : t('payment.unresolved.removeMany', { n: unresolvedCartItems.length })}
            </button>
          </div>
        )}
        <div className="flex flex-wrap gap-2">
          {(['seat', 'amount', 'items'] as SplitMode[]).map((m) => (
            <button
              key={m}
              disabled={confirming}
              onClick={() => setMode(m)}
              className={`h-11 px-5 rounded-lg text-sm font-semibold ${
                mode === m
                  ? 'bg-pos-text text-pos-bg'
                  : 'bg-white/8 text-pos-text hover:bg-white/14'
              }`}
            >
              {t(`payment.split.mode.${m}`)}
            </button>
          ))}
        </div>
        <div className="rounded-xl bg-pos-card border border-pos-border p-4">
          <div className="flex items-center gap-3 mb-4">
            <label className="text-sm text-pos-muted">{t('payment.split.numberOfSplits')}</label>
            <div className="flex items-center gap-1">
              <button
                className="w-9 h-9 rounded-lg bg-white/10 text-pos-text"
                disabled={confirming}
                onClick={() => setSplitCount(Math.max(2, seats - 1))}
              >
                −
              </button>
              <span className="w-9 text-center text-base font-bold text-pos-text">{seats}</span>
              <button
                className="w-9 h-9 rounded-lg bg-white/10 text-pos-text"
                disabled={confirming}
                onClick={() => setSplitCount(seats + 1)}
              >
                +
              </button>
            </div>
            <span className="text-xs text-pos-muted ms-auto">
              {t('payment.split.evenSplit', { amount: formatCurrency(evenSplit) })}
            </span>
          </div>

          {mode !== 'amount' && (
            <div className="space-y-3">
              {mode === 'items' && <p className="text-sm text-pos-muted">{t('payment.split.itemsHint')}</p>}
              {items.map((it) => (
                <div
                  key={it.id}
                  className="flex items-center justify-between p-3 rounded-lg bg-white/6 border border-pos-border"
                >
                  <div>
                    <div className="text-sm text-pos-text">
                      {it.quantity}× {it.name}
                    </div>
                    <div className="text-xs text-pos-muted">
                      {formatCurrency(it.price * it.quantity)}
                    </div>
                  </div>
                  <select
                    aria-label={it.name}
                    disabled={confirming}
                    value={assignments[it.id] ?? 0}
                    onChange={(e) =>
                      setAssignments((prev) => ({ ...prev, [it.id]: Number(e.target.value) }))
                    }
                    className="h-10 rounded-lg bg-white/10 text-pos-text px-3 text-sm"
                  >
                    {Array.from({ length: seats }).map((_, i) => (
                      <option key={i} value={i}>
                        {splitLabel(i + 1)}
                      </option>
                    ))}
                  </select>
                </div>
              ))}
              <div className="grid grid-cols-2 gap-2 mt-4">
                {seatTotals.map((seatTotal, i) => (
                  <div
                    key={i}
                    className="p-3 rounded-lg bg-white/6 border border-pos-border text-center"
                  >
                    <div className="text-xs text-pos-muted">{splitLabel(i + 1)}</div>
                    <div className="text-lg font-bold text-pos-text">{formatCurrency(seatTotal)}</div>
                  </div>
                ))}
              </div>
              {!ready && <p className="text-xs text-amber-300">{t('payment.split.needsTwo')}</p>}
            </div>
          )}

          {mode === 'amount' && (
            <div className="space-y-2">
              {amountSplits.map((raw, idx) => (
                <div key={idx} className="flex items-center gap-3">
                  <span className="text-sm text-pos-muted w-20">
                    {t('payment.split.splitN', { n: idx + 1 })}
                  </span>
                  <input
                    type="number"
                    inputMode="decimal"
                    aria-label={t('payment.split.splitN', { n: idx + 1 })}
                    disabled={confirming}
                    value={raw}
                    onChange={(e) => updateAmount(idx, e.target.value)}
                    className="min-w-0 flex-1 h-11 px-3 rounded-lg bg-white/10 text-pos-text"
                  />
                </div>
              ))}
              <p
                className={`text-xs mt-2 ${
                  amountMatchesTotal ? 'text-pos-muted' : 'text-amber-300'
                }`}
              >
                {t('payment.split.sum', {
                  sum: formatCurrency(amountSum),
                  total: formatCurrency(total),
                })}
                {amountMatchesTotal ? '' : ` ${t('payment.split.mustMatch')}`}
              </p>
              {amounts.some(isTooFine) && (
                <p className="text-xs text-amber-300">{t('payment.split.twoDecimals')}</p>
              )}
              {hasEmptyPart && <p className="text-xs text-amber-300">{t('payment.split.emptyPart')}</p>}
            </div>
          )}
        </div>
        <button
          onClick={() => void confirm()}
          disabled={confirming || discountSending || !ready}
          className="w-full h-14 rounded-xl bg-pos-text text-pos-bg font-bold text-base hover:opacity-90 transition disabled:opacity-40"
        >
          {confirming ? t('payment.split.splitting') : t('payment.split.confirm')}
        </button>
      </div>
    </ScreenLayout>
  );
};

export default SplitBillScreen;
