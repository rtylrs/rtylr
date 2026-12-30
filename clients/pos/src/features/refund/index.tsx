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
import { useCapabilities } from '../../shared/hooks/useCapabilities';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useReceiptsStore } from '../../shared/stores/receiptsStore';
import { formatCurrency } from '../../shared/utils/format';
import { cashChoice, cashLimit, readCashPart, type CashPart } from './refundCash';
import { processRefund } from './refundWorkflow';
import { isRetryableTransportError } from '../../shared/utils/errorClassify';
import { errorText } from '../../shared/utils/translatableError';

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

const RefundScreen: React.FC = () => {
  const { t } = useTranslation();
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
  const [unconfirmedOrder, setUnconfirmedOrder] = useState<string>();
  const unconfirmed = !!orderId && unconfirmedOrder === orderId;
  const [refusedOrderId, setRefusedOrderId] = useState<string>();
  const giftRefundRefused = !!orderId && refusedOrderId === orderId;
  const [drawerRefusedOrder, setDrawerRefusedOrder] = useState<string>();
  const drawerRefused = !!orderId && drawerRefusedOrder === orderId;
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
  // The retry resends with the same key, so it must resend the same refund.
  const frozen = busy || unconfirmed;
  // A disabled button alone is not enough: two clicks in one tick both read
  // `busy === false`, so the guard is a ref that flips before the first await.
  const refundingRef = useRef(false);
  // Once a refund for this order is sent and not settled, its total and method
  // stay as sent: a late order detail must not change what the retry resends.
  const sentFor = useRef<string | undefined>(undefined);
  const heldDetail = useRef<{ orderId: string; order: Order | null } | undefined>(undefined);
  const receipt = useReceiptsStore((s) => (orderId ? s.byOrder(orderId) : undefined));
  const recordCashRefund = useCashDrawerStore((s) => s.recordCashRefund);
  const { canRefund } = useCapabilities();
  // Server order data backs the full-refund total and the default refund
  // tender; local receipts rarely exist for server order ids.
  const [order, setOrder] = useState<Order | null>(null);
  // Nothing is picked until the order is read or the cashier picks: a refund
  // that was not cash must not leave the drawer because nobody looked.
  const [picked, setPicked] = useState<{ orderId?: string; method: 'cash' | 'other' }>();
  const refundMethod = picked && picked.orderId === orderId ? picked.method : undefined;
  const [typedCash, setTypedCash] = useState<{ orderId?: string; full: boolean; value: string }>();
  const [cashRefusedOrder, setCashRefusedOrder] = useState<string>();
  const cashRefused = !!orderId && cashRefusedOrder === orderId;
  const applyDetail = (detail: Order | null) => {
    setOrder(detail);
    if (!detail) return;
    if (detail.paymentMethod && detail.paymentMethod !== 'cash') setPicked({ orderId, method: 'other' });
    else setPicked((kept) => (kept && kept.orderId === orderId ? kept : { orderId, method: 'cash' }));
  };

  useEffect(() => {
    const id = Number(orderId);
    if (!orderId || !Number.isInteger(id) || id <= 0) return;
    let active = true;
    orderClient
      .getOrderDetail({ orderId: String(id) })
      .then((res) => {
        if (!active) return;
        if (sentFor.current === orderId) {
          heldDetail.current = { orderId, order: res.order ?? null };
          return;
        }
        applyDetail(res.order ?? null);
      })
      .catch(() => {
        // Total falls back to the local receipt; the workflow throws an
        // honest error when neither source has a total.
      });
    return () => {
      active = false;
    };
  }, [orderId]);

  const cash = cashChoice(order?.id === orderId ? order : null);
  const refundTotal = fullRefund ? (order?.total || receipt?.total || 0) : Number(amount) || 0;
  const limit = cashLimit(cash, refundMethod === 'cash', refundTotal);
  // A full refund starts from the cash left on the order; a partial one starts
  // empty, because only the cashier knows which part goes back.
  const cashInput =
    typedCash && typedCash.orderId === orderId && typedCash.full === fullRefund
      ? typedCash.value
      : fullRefund && limit !== null
        ? String(limit)
        : '';
  const cashPart: CashPart | null =
    cash.kind === 'other'
      ? 'none'
      : limit !== null
        ? readCashPart(cashInput, refundTotal, limit)
        : refundMethod === undefined
          ? null
          : refundMethod === 'cash'
            ? 'all'
            : 'none';
  const cashShown = cashPart === 'all' ? refundTotal : cashPart === 'none' ? 0 : cashPart;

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

  const submit = async (retry = false) => {
    // A double refund pays the customer twice, so the second click must be a
    // no-op rather than a second request.
    if (refundingRef.current || (unconfirmed && !retry) || giftRefundRefused || cashPart === null) return;
    const idempotencyKey = keyFor(orderId);
    let dispatched = false;
    refundingRef.current = true;
    sentFor.current = orderId;
    setBusy(true);
    try {
      await trade.run(async ({ businessId, settle, check }) => {
        if (!confirmedFor.current() || (order && (order.id !== orderId ||
            (order.ownerId !== undefined && order.ownerId !== businessId)))) throw new DrawerTradeError();
        await processRefund({
          orderId,
          fullRefund,
          amountInput: amount,
          ...(reasonLists ? choicePayload(choice) : { reason }),
          orderTotal: order?.total,
          receipt,
          cashPart,
          refundOrder: payload => settle(async () => {
            dispatched = true;
            try {
              const response = await orderRefundClient.processRefund(payload, {
                headers: { [BUSINESS_ID_HEADER]: businessId, 'Idempotency-Key': idempotencyKey },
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
              throw error;
            }
          }),
          recordCashRefund: (value, id) => { check(); recordCashRefund(value, id); },
        });
        check();
      });
      if (!trade.current()) return;
      sentFor.current = undefined;
      setUnconfirmedOrder(undefined);
      toast.success(t('refund.processed'));
      setConfirm(false);
      navigate('/receipts');
    } catch (error) {
      if (!dispatched) {
        sentFor.current = undefined;
        // Nothing was sent, so a detail that came in meanwhile applies now.
        const held = heldDetail.current;
        heldDetail.current = undefined;
        if (held && held.orderId === orderId) applyDetail(held.order);
      }
      // A lost acknowledgement can still mean money moved: only the same key may retry.
      if (dispatched) {
        setUnconfirmedOrder(orderId);
        setConfirm(false);
      } else if (trade.current() && error instanceof ApiError && error.statusCode === 409 &&
          getOneKitErrorMessage(error, '') === 'Gift card payments cannot be refunded') {
        setConfirm(false);
        setRefusedOrderId(orderId);
      } else if (trade.current() && error instanceof ApiError && error.statusCode === 409 &&
          getOneKitErrorMessage(error, '') === 'Open a register at this location to refund cash') {
        setConfirm(false);
        setDrawerRefusedOrder(orderId);
      } else if (trade.current() && error instanceof ApiError && error.statusCode === 409 &&
          getOneKitErrorMessage(error, '') === 'The cash part is more than the cash left to refund on this order') {
        setConfirm(false);
        setCashRefusedOrder(orderId);
        reloadOrder();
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
  const subtitle = orderId ? t('orders.orderNumber', { number: orderId }) : t('pos.order.title');

  if (!canRefund) {
    return (
      <ScreenLayout title={t('refund.title')} subtitle={subtitle}>
        <ManagerRequired action={t('refund.managerAction')} />
      </ScreenLayout>
    );
  }

  return (
    <ScreenLayout title={t('refund.title')} subtitle={subtitle}>
      <div className="p-5 max-w-xl space-y-5">
        <div className="grid grid-cols-2 gap-2">
          <button
            onClick={() => setFullRefund(true)}
            disabled={frozen}
            className={`h-14 rounded-lg font-semibold disabled:opacity-50 ${
              fullRefund ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
            }`}
          >
            {t('refund.full')}
          </button>
          <button
            onClick={() => setFullRefund(false)}
            disabled={frozen}
            className={`h-14 rounded-lg font-semibold disabled:opacity-50 ${
              !fullRefund ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
            }`}
          >
            {t('refund.partial')}
          </button>
        </div>
        {!fullRefund && (
          <div className="space-y-1">
            <label className="text-xs text-pos-muted">{t('refund.amount')}</label>
            <input
              type="number"
              inputMode="decimal"
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
              disabled={frozen}
              placeholder="0.00"
              className="w-full h-12 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none focus:border-white/25 disabled:opacity-50"
            />
          </div>
        )}
        {reasonLists ? (
          <ReasonPicker kind="refund" value={choice} onChange={setChoice} disabled={frozen} />
        ) : (
          <div className="space-y-1">
            <label className="text-xs text-pos-muted">{t('refund.reason')}</label>
            <select
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              disabled={frozen}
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
              disabled={frozen}
              className={`h-12 rounded-lg font-semibold disabled:opacity-50 ${
                refundMethod === 'cash' ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
              }`}
            >
              {t('shared.paymentMethod.cash')}
            </button>
            <button
              type="button"
              onClick={() => setPicked({ orderId, method: 'other' })}
              disabled={frozen}
              className={`h-12 rounded-lg font-semibold disabled:opacity-50 ${
                refundMethod === 'other' ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
              }`}
            >
              {t('refund.cardOther')}
            </button>
          </div>
          {refundMethod === undefined && (
            <p className="text-[11px] text-pos-muted">{t('refund.pickMethod')}</p>
          )}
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
              type="number"
              inputMode="decimal"
              min="0"
              value={cashInput}
              onChange={(e) => setTypedCash({ orderId, full: fullRefund, value: e.target.value })}
              disabled={frozen}
              aria-describedby="refund-cash-part-hint"
              aria-invalid={cashInput !== '' && cashPart === null}
              className="w-full h-12 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none focus:border-white/25 disabled:opacity-50"
            />
            <p id="refund-cash-part-hint" className="text-[11px] text-pos-muted">
              {t('refund.cashPartHint', { left: formatCurrency(limit) })}
            </p>
            {cashInput !== '' && cashPart === null && (
              <p className="text-xs text-destructive">{t('refund.errors.cashPart')}</p>
            )}
          </div>
        )}
        {giftRefundRefused && (
          <p role="alert" className="text-sm font-medium text-destructive">
            {t('refund.giftCardUnavailable')}
          </p>
        )}
        {drawerRefused && (
          <p role="alert" className="text-sm font-medium text-destructive">
            {t('refund.errors.registerRequired')}
          </p>
        )}
        {cashRefused && (
          <p role="alert" className="text-sm font-medium text-destructive">
            {t('refund.errors.cashLeft')}
          </p>
        )}
        {unconfirmed && (
          <div className="space-y-2">
            <p role="alert" className="text-destructive font-medium">{t('refund.unconfirmed')}</p>
            <button
              type="button"
              disabled={busy}
              onClick={() => { confirmedFor.current = trade.current; void submit(true); }}
              className="w-full h-12 rounded-xl bg-pos-card border border-pos-border text-pos-text font-semibold disabled:opacity-50"
            >
              {busy ? t('refund.refunding') : t('refund.retrySame')}
            </button>
          </div>
        )}
        <button
          onClick={() => { confirmedFor.current = trade.current; setDrawerRefusedOrder(undefined); setCashRefusedOrder(undefined); setConfirm(true); }}
          disabled={unconfirmed || giftRefundRefused || busy || (!fullRefund && !Number(amount)) || cashPart === null || (reasonLists && !choiceReady(choice))}
          className="w-full h-14 rounded-xl bg-destructive text-white font-bold text-base disabled:opacity-50"
        >
          {fullRefund
            ? t('refund.issueFull')
            : t('refund.issueAmount', { amount: formatCurrency(Number(amount) || 0) })}
        </button>
      </div>
      <ConfirmModal
        open={confirm}
        title={t('refund.confirmTitle')}
        message={
          cashShown === null
            ? t('refund.confirmMessage')
            : `${t('refund.confirmParts', {
                cash: formatCurrency(cashShown),
                other: formatCurrency(Math.max(refundTotal - cashShown, 0)),
              })} ${t('refund.confirmMessage')}`
        }
        confirmText={busy ? t('refund.refunding') : t('refund.confirm')}
        pending={busy}
        danger
        onCancel={() => {
          if (refundingRef.current) return;
          setConfirm(false);
        }}
        onConfirm={() => void submit()}
      />
    </ScreenLayout>
  );
};

export default RefundScreen;
