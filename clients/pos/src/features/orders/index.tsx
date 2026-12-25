import { createOneKitClient } from '@voxire/api';
import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AlertTriangle, Bike, ChevronLeft, ChevronRight, Globe, ReceiptText, Undo2, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useNavigate, useSearchParams } from 'react-router-dom';
import { toast } from 'sonner';
import { useDebounce } from '@voxire/utils';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import ScreenLayout from '../../layouts/ScreenLayout';
import ConfirmModal from '../../shared/components/ConfirmModal';
import ReasonPicker from '../../shared/components/ReasonPicker';
import {
  NO_CHOICE,
  choicePayload,
  choiceReady,
  type ReasonChoice,
} from '../../shared/services/reasons/reasonChoice';
import { useCapabilities } from '../../shared/hooks/useCapabilities';
import SearchBar from '../../shared/components/SearchBar';
import EmptyState from '../../shared/components/EmptyState';
import Skeleton from '../../shared/components/Skeleton';
import OrderNotes from '../../shared/components/OrderNotes';
import OrderStatusBadge from '../../shared/components/OrderStatusBadge';
import ReceiptPreview from '../../shared/components/ReceiptPreview';
import PrintButton from '../../shared/components/PrintButton';
import type { OrderStatus, Receipt } from '../../shared/types/pos';
import { formatCurrency, formatDate } from '../../shared/utils/format';
import { parseOrderNotes } from '../../shared/utils/orderNotes';
import { isOrderFinalized, isVoidable, orderStatusLabel } from '../../shared/utils/orderStatus';
import { OrderServiceClient } from '@voxire/voxie/pos/orders/v1/client';
import { ReceiptServiceClient } from '@voxire/voxie/pos/receipt/v1/client';
import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { closeIdentity } from '../close-session/closeIdentity';
import { useCloseIdentity } from '../close-session/useCloseIdentity';
import { resolveViewedSessionId } from '../close-session/closeSessionWorkflow';
import { receiptBalanceDue } from '../payment/receiptArtifact';
import { buildReceiptFromOrder } from '../receipts/orderReceipt';
import { useBusinessName } from '../../shared/hooks/useBusinessName';
import { receiptOrderNumbers, shortOrderNumber } from '../../shared/utils/orderNumber';
import DriverPicker from './DriverPicker';
import { driverId, driverLocation, takesDriver } from './orderDriver';
import OrderViewSwitch, { orderViewTabId } from './OrderViewSwitch';
import { refusalText } from '../../shared/utils/translatableError';
import {
  ACTIVE_ORDER_STATUSES,
  orderViewOf,
  orderViewStatuses,
  orderViewStatusQuery,
  sortActiveOrders,
  type OrderView,
  type OrderViewStatus,
} from './orderViews';

/** Orders cannot be charged again once settled ('completed' is a legacy server value). */
function isSettled(status: string | undefined): boolean {
  return isOrderFinalized((status ?? '') as OrderStatus) || status === 'completed';
}

/** What the server can still refund: paid, not reversed, and not on a customer's account. */
function isRefundable(order: Order): boolean {
  return (
    order.paymentStatus === 'paid' &&
    !['voided', 'cancelled', 'refunded'].includes(String(order.status ?? '')) &&
    order.paymentMethod !== 'on_account'
  );
}

const SCOPES = ['all', 'online', 'shift'] as const;
type OrderScope = (typeof SCOPES)[number];

type OrderFilter = OrderViewStatus | 'all';
const PAGE_SIZE = 25;
// Active orders load whole (per status, newest first) so they can be sorted
// oldest first here; the server caps a page at 200.
const ACTIVE_FETCH_LIMIT = 200;
const PAST_STATUS_QUERY = orderViewStatusQuery('past', 'all');
const VIEW_PANEL_ID = 'orders-view-panel';
const orderClient = createOneKitClient(OrderServiceClient, 'pos');
const receiptClient = createOneKitClient(ReceiptServiceClient, 'pos');

const NEXT_KITCHEN_STATUS: Record<string, string> = {
  pending: 'confirmed',
  confirmed: 'preparing',
  preparing: 'ready',
  ready: 'served',
};

function isOnlineMenuOrder(order: Order): boolean {
  const sid = String(order.sessionId ?? '').trim();
  return sid === '' || sid === '0';
}

function fullOrderNumber(order: Order): string {
  return order.orderNumber || String(order.id ?? '');
}

/** "#4": what staff, the receipt and Rennili call ORD-20261202-0004. */
function orderLabel(order: Order): string {
  return `#${shortOrderNumber(fullOrderNumber(order))}`;
}

function orderItemsPreview(
  order: Order,
  t: ReturnType<typeof useTranslation>['t']
): string | null {
  const items = order.items ?? [];
  if (items.length === 0) return null;

  const preview = items
    .slice(0, 3)
    .map((item) => `${item.quantity}x ${item.name}`)
    .join(t('orders.listSeparator'));
  const remaining = items.length - 3;

  return remaining > 0 ? t('orders.itemsMore', { preview, count: remaining }) : preview;
}

const OrdersScreen: React.FC = () => <OrdersForOperator key={useCloseIdentity()} />;

const OrdersForOperator: React.FC = () => {
  const latest = useRef(0);
  useEffect(() => () => { latest.current++; }, []);
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const [params] = useSearchParams();
  // Reopening PAID orders is a manager capability, not a URL toggle: without
  // this gate any cashier could append ?reopen=1 and un-pay an order.
  const { canVoid, canRefund } = useCapabilities();
  const reopenMode = params.get('reopen') === '1' && canVoid;

  const [activeOrders, setActiveOrders] = useState<Order[]>([]);
  const [activeTruncated, setActiveTruncated] = useState(false);
  const [pastOrders, setPastOrders] = useState<Order[]>([]);
  const [counts, setCounts] = useState<Record<OrderView, number | null>>({ active: null, past: null });
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [search, setSearch] = useState('');
  const debouncedSearch = useDebounce(search, 250);
  const [scope, setScope] = useState<OrderScope>('all');
  // The reopen override is for paid orders, which live under Past.
  const [view, setView] = useState<OrderView>(() =>
    reopenMode || params.get('view') === 'past' ? 'past' : 'active'
  );
  const [filter, setFilter] = useState<OrderFilter>('all');
  const [page, setPage] = useState(1);
  const [total, setTotal] = useState(0);
  const [hasMore, setHasMore] = useState(false);
  const [reopening, setReopening] = useState<string | null>(null);
  const [updatingStatus, setUpdatingStatus] = useState<string | null>(null);
  const [voiding, setVoiding] = useState<string | null>(null);
  // With the Register on, a void asks for a reason from the owner's list.
  const reasonLists = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  const [voidTarget, setVoidTarget] = useState<Order | null>(null);
  const [voidChoice, setVoidChoice] = useState<ReasonChoice>(NO_CHOICE);
  const [driverTarget, setDriverTarget] = useState<Order | null>(null);
  const [noSession, setNoSession] = useState(false);
  const [activeReceipt, setActiveReceipt] = useState<Receipt | null>(null);
  const [receiptOrder, setReceiptOrder] = useState<Order | null>(null);
  const [loadingReceipt, setLoadingReceipt] = useState(false);
  const [receiptEmail, setReceiptEmail] = useState('');
  const [emailingReceipt, setEmailingReceipt] = useState(false);
  const businessName = useBusinessName();

  // Active chips filter the loaded active orders in place; only Past pages
  // through the server.
  const pastFilter: OrderFilter = view === 'past' ? filter : 'all';
  const pastPage = view === 'past' ? page : 1;

  const loadOrders = useCallback(async () => {
    const request = ++latest.current;
    const origin = closeIdentity();
    const current = () => request === latest.current && origin === closeIdentity();
    setLoading(true);
    setError(null);
    setNoSession(false);
    try {
      // Only scope by open register session on "This Shift"; "All Orders" and
      // "Online Menu" omit sessionId so public digital menu orders (session_id IS NULL)
      // appear directly in POS alongside register orders.
      const sessionId = scope === 'shift' ? String(await resolveViewedSessionId()) : undefined;
      if (!current()) return;
      const online = scope === 'online';
      const query = {
        ...(sessionId ? { sessionId } : {}),
        dateFrom: '',
        dateTo: '',
        search: debouncedSearch.trim(),
      };
      // One request per status, as the sidebar counts them, so the totals add
      // up to its live badge.
      const activeRequest = Promise.all(
        ACTIVE_ORDER_STATUSES.map((status) =>
          orderClient.listOrders({ ...query, status, page: 1, pageSize: ACTIVE_FETCH_LIMIT })
        )
      );
      const pastRequest =
        view === 'past'
          ? orderClient.listOrders({
              ...query,
              status: orderViewStatusQuery('past', pastFilter),
              page: pastPage,
              pageSize: PAGE_SIZE,
            })
          : null;
      const pastCountRequest =
        online || (view === 'past' && pastFilter === 'all')
          ? null
          : orderClient.listOrders({ ...query, status: PAST_STATUS_QUERY, page: 1, pageSize: 1 });
      const [activePages, pastRes, pastCountRes] = await Promise.all([
        activeRequest,
        pastRequest,
        pastCountRequest,
      ]);

      if (!current()) return;
      const fetchedActive = activePages.flatMap((res) => res.orders ?? []);
      const nextActive = online ? fetchedActive.filter(isOnlineMenuOrder) : fetchedActive;
      setActiveOrders(nextActive);
      setActiveTruncated(activePages.some((res) => res.hasMore));

      if (pastRes) {
        const rawPast = pastRes.orders ?? [];
        const nextPast = online ? rawPast.filter(isOnlineMenuOrder) : rawPast;
        setPastOrders(nextPast);
        setTotal(online ? nextPast.length : (pastRes.total ?? 0));
        setHasMore(online ? false : (pastRes.hasMore ?? false));
      }

      // Online Menu is filtered here, page by page, so its past total is unknown.
      const pastCount = online ? null : ((pastCountRes ?? pastRes)?.total ?? 0);
      setCounts({
        active: online ? nextActive.length : activePages.reduce((sum, res) => sum + (res.total ?? 0), 0),
        past: pastCount,
      });
    } catch (e) {
      if (!current()) return;
      if (scope === 'shift' && e instanceof Error && e.message.includes('No open register session')) {
        setNoSession(true);
        setActiveOrders([]);
        setPastOrders([]);
        setCounts({ active: null, past: null });
        setTotal(0);
        setHasMore(false);
        return;
      }
      const err = e as {
        response?: { data?: { message?: string } };
        message?: string;
      };
      // An empty message means none came back; the fallback is translated at render.
      setError(err?.response?.data?.message ?? '');
      // Unknown is not zero.
      setCounts({ active: null, past: null });
    } finally {
      if (current()) setLoading(false);
    }
  }, [debouncedSearch, pastFilter, pastPage, scope, view]);

  useEffect(() => {
    void loadOrders();
  }, [loadOrders]);

  const visibleOrders = useMemo(() => {
    if (view === 'past') return pastOrders.filter((o) => orderViewOf(o.status) === 'past');
    return sortActiveOrders(
      activeOrders.filter(
        (o) => orderViewOf(o.status) === 'active' && (filter === 'all' || o.status === filter)
      )
    );
  }, [activeOrders, filter, pastOrders, view]);

  /** Moves an order between Active and Past after a status change succeeds. */
  const applyStatusChange = (order: Order, nextStatus: string) => {
    const updated: Order = { ...order, status: nextStatus };
    const from = orderViewOf(order.status);
    const to = orderViewOf(nextStatus);
    setActiveOrders((prev) => {
      const rest = prev.filter((o) => o.id !== order.id);
      return to === 'active' ? [...rest, updated] : rest;
    });
    setPastOrders((prev) => prev.map((o) => (o.id === order.id ? updated : o)));
    if (from === to) return;
    const shift = (current: number | null, viewName: OrderView) =>
      current === null ? null : current + (to === viewName ? 1 : 0) - (from === viewName ? 1 : 0);
    setCounts((prev) => ({ active: shift(prev.active, 'active'), past: shift(prev.past, 'past') }));
  };

  const changeView = (next: OrderView) => {
    if (next === view) return;
    setView(next);
    setFilter('all');
    setPage(1);
  };

  const handleAdvanceStatus = async (e: React.MouseEvent, order: Order, nextStatus: string) => {
    e.stopPropagation();
    const id = String(order.id);
    setUpdatingStatus(id);
    try {
      await orderClient.updateOrderStatus({
        orderId: id,
        body: { status: nextStatus },
      });
      applyStatusChange(order, nextStatus);
      const toastValues = { order: orderLabel(order) };
      toast.success(
        nextStatus === 'confirmed'
          ? t('orders.toast.confirmed', toastValues)
          : nextStatus === 'preparing'
            ? t('orders.toast.preparing', toastValues)
            : nextStatus === 'ready'
              ? t('orders.toast.ready', toastValues)
              : t('orders.toast.served', toastValues)
      );
    } catch (err) {
      const ex = err as {
        response?: { data?: { message?: string } };
        message?: string;
      };
      toast.error(ex?.response?.data?.message ?? t('orders.toast.updateFailed'));
    } finally {
      setUpdatingStatus(null);
    }
  };

  const handleReopen = async (e: React.MouseEvent, order: Order) => {
    e.stopPropagation();
    setReopening(String(order.id));
    try {
      await orderClient.updateOrderStatus({
        orderId: String(order.id),
        body: { status: 'pending' },
      });
      applyStatusChange(order, 'pending');
      toast.success(t('orders.toast.reopened', { order: orderLabel(order) }));
    } catch (err) {
      const e = err as {
        response?: { data?: { message?: string } };
        message?: string;
      };
      toast.error(e?.response?.data?.message ?? t('orders.toast.reopenFailed'));
    } finally {
      setReopening(null);
    }
  };

  // The full number too: "#4" repeats every day. Its hyphens do not break, so a
  // narrow dialog never splits it, which in Arabic reorders its pieces.
  const voidQuestion = (order: Order): string =>
    t('orders.voidConfirm', {
      order: orderLabel(order),
      number: fullOrderNumber(order).replace(/-/g, '\u2011'),
    });

  const voidOrder = async (order: Order, reason: { reason: string; note?: string }): Promise<boolean> => {
    setVoiding(String(order.id));
    try {
      await orderClient.voidOrder({ orderId: String(order.id), ...reason });
      applyStatusChange(order, 'voided');
      toast.success(t('orders.toast.voided', { order: orderLabel(order) }));
      return true;
    } catch (err) {
      const e = err as {
        response?: { data?: { message?: string } };
        message?: string;
      };
      toast.error(refusalText(err, t) ?? e?.response?.data?.message ?? t('orders.toast.voidFailed'));
      return false;
    } finally {
      setVoiding(null);
    }
  };

  const handleVoid = async (e: React.MouseEvent, order: Order) => {
    e.stopPropagation();
    if (reasonLists) {
      setVoidChoice(NO_CHOICE);
      setVoidTarget(order);
      return;
    }
    if (!window.confirm(voidQuestion(order))) return;
    await voidOrder(order, { reason: 'Manager void' });
  };

  const confirmVoid = async () => {
    if (!voidTarget || !choiceReady(voidChoice)) return;
    // The dialog stays open on a refusal, so the cashier keeps their reason.
    if (await voidOrder(voidTarget, choicePayload(voidChoice))) setVoidTarget(null);
  };

  const applyDriver = (order: Order, driverUserId?: string, driverName?: string) => {
    const update = (orders: Order[]) =>
      orders.map((o) => (o.id === order.id ? { ...o, driverUserId, driverName } : o));
    setActiveOrders(update);
    setPastOrders(update);
    setDriverTarget(null);
    const values = { order: orderLabel(order), name: driverName ?? '' };
    toast.success(
      driverUserId ? t('orders.driver.saved', values) : t('orders.driver.cleared', values)
    );
  };

  const handleOpenReceipt = async (e: React.MouseEvent, order: Order) => {
    e.stopPropagation();
    const initialReceipt = buildReceiptFromOrder(order);
    setActiveReceipt(initialReceipt);
    setReceiptOrder(order);
    setReceiptEmail('');

    const hasPricedItems = initialReceipt.items.some((item) => item.price > 0);
    if (hasPricedItems || !order.id) return;

    setLoadingReceipt(true);
    try {
      const detail = await orderClient.getOrderDetail({ orderId: String(order.id) });
      if (detail.order) {
        setActiveReceipt(buildReceiptFromOrder(detail.order));
      }
    } catch {
      // Keep the summary receipt built from the list row if detail fetch fails.
    } finally {
      setLoadingReceipt(false);
    }
  };

  const handleEmailReceipt = async () => {
    if (!activeReceipt || !receiptEmail.trim()) return;
    setEmailingReceipt(true);
    try {
      await receiptClient.emailReceipt({ id: activeReceipt.id, email: receiptEmail.trim() });
      toast.success(t('receipts.emailed'));
      setReceiptEmail('');
    } catch {
      toast.error(t('receipts.emailFailed'));
    } finally {
      setEmailingReceipt(false);
    }
  };

  const pageStart = visibleOrders.length > 0 ? (page - 1) * PAGE_SIZE + 1 : 0;
  const pageEnd = visibleOrders.length > 0 ? pageStart + visibleOrders.length - 1 : 0;
  const filters: readonly OrderFilter[] = ['all', ...orderViewStatuses(view)];
  const receiptNumbers = activeReceipt ? receiptOrderNumbers(activeReceipt) : null;
  const scopeLabels: Record<OrderScope, string> = {
    all: t('orders.scopes.all'),
    online: t('orders.scopes.online'),
    shift: t('orders.scopes.shift'),
  };
  const kitchenLabels: Record<string, string> = {
    confirmed: t('orders.kitchen.confirm'),
    preparing: t('orders.kitchen.startPreparing'),
    ready: t('orders.kitchen.markReady'),
    served: t('orders.kitchen.markServed'),
  };

  return (
    <ScreenLayout title={t('orders.title')}>
      <div className="w-full p-5 space-y-4">
        {reopenMode && (
          <div className="p-3 rounded-lg bg-amber-500/10 border border-amber-500/30 text-amber-300 text-xs">
            {t('orders.reopenBanner')}
          </div>
        )}
        <SearchBar
          value={search}
          onChange={(value) => {
            setPage(1);
            setSearch(value);
          }}
          placeholder={t('orders.searchPlaceholder')}
        />
        <div className="flex flex-wrap items-center justify-between gap-3">
          <OrderViewSwitch value={view} counts={counts} onChange={changeView} panelId={VIEW_PANEL_ID} />
          <div className="flex flex-wrap items-center gap-2">
            {SCOPES.map((s) => (
              <button
                key={s}
                type="button"
                onClick={() => {
                  setPage(1);
                  setScope(s);
                }}
                className={`h-9 px-3.5 rounded-lg text-xs font-semibold transition-colors ${
                  scope === s
                    ? 'bg-emerald-500/20 border border-emerald-500/40 text-emerald-300'
                    : 'bg-white/8 text-pos-muted hover:text-pos-text'
                }`}
              >
                {scopeLabels[s]}
              </button>
            ))}
            <button
              type="button"
              onClick={() => void loadOrders()}
              className="h-9 px-3 rounded-lg bg-white/8 text-xs font-semibold text-pos-text hover:bg-white/15"
            >
              {t('orders.refresh')}
            </button>
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          {filters.map((f) => (
            <button
              key={f}
              type="button"
              aria-pressed={filter === f}
              onClick={() => {
                setPage(1);
                setFilter(f);
              }}
              className={`h-10 px-4 rounded-lg text-xs font-semibold uppercase ${
                filter === f ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
              }`}
            >
              {f === 'all' ? t('orders.filters.all') : orderStatusLabel(f, t)}
            </button>
          ))}
        </div>
        <div id={VIEW_PANEL_ID} role="tabpanel" aria-labelledby={orderViewTabId(view)}>
          {loading ? (
            <Skeleton rows={8} />
          ) : noSession ? (
            <EmptyState
              icon={AlertTriangle}
              title={t('orders.noSession.title')}
              message={t('orders.noSession.message')}
            />
          ) : error !== null ? (
            <EmptyState
              icon={AlertTriangle}
              title={t('orders.loadFailedTitle')}
              message={error || t('orders.loadFailed')}
            />
          ) : visibleOrders.length === 0 ? (
            view === 'active' ? (
              <EmptyState
                icon={ReceiptText}
                title={t('orders.emptyActive.title')}
                message={t('orders.emptyActive.message')}
              />
            ) : (
              <EmptyState icon={ReceiptText} title={t('orders.emptyPast')} />
            )
          ) : (
            <>
              {view === 'active' && activeTruncated && (
                <p className="mb-2 text-xs text-amber-300">
                  {t('orders.truncated', { limit: ACTIVE_FETCH_LIMIT })}
                </p>
              )}
              <ul className="space-y-2">
                {visibleOrders.map((o) => {
                  const preview = orderItemsPreview(o, t);
                  const onlineOrder = isOnlineMenuOrder(o);
                  const nextStatus = NEXT_KITCHEN_STATUS[String(o.status ?? '').toLowerCase()];
                  // Settled orders must not re-enter the payment flow; reopening
                  // a paid order is the explicit manager exception.
                  const settled = isSettled(o.status as string);
                  const fullNumber = fullOrderNumber(o);
                  const shortNumber = shortOrderNumber(fullNumber);
                  const awaitingAcceptance = view === 'active' && o.status === 'pending';

                  return (
                    <li
                      key={o.id}
                      className={`p-4 rounded-xl bg-pos-card border hover:border-white/20 cursor-pointer transition ${
                        awaitingAcceptance ? 'border-amber-500/40' : 'border-pos-border'
                      }`}
                      title={
                        settled && !reopenMode
                          ? t('orders.settledHint')
                          : undefined
                      }
                      onClick={() => {
                        if (reopenMode || settled) return;
                        navigate(`/payment/${o.id}`);
                      }}
                    >
                      <div className="flex flex-wrap justify-between items-center gap-3">
                        <div className="flex flex-wrap items-center gap-2.5 min-w-0">
                          <span className="flex items-baseline gap-2 min-w-0">
                            <span className="text-xl font-bold leading-none text-pos-text tabular-nums">
                              #{shortNumber}
                            </span>
                            {fullNumber !== shortNumber && (
                              <span className="text-[11px] text-pos-muted truncate">{fullNumber}</span>
                            )}
                          </span>
                          <OrderStatusBadge status={o.status as OrderStatus} />
                          {onlineOrder && (
                            <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] font-semibold bg-sky-500/15 border border-sky-500/30 text-sky-300">
                              <Globe className="w-3 h-3" />
                              {t('orders.scopes.online')}
                            </span>
                          )}
                          {o.customerName && (
                            <span className="text-xs text-pos-text/80 truncate">{o.customerName}</span>
                          )}
                          {o.tableId && o.tableId !== '0' && (
                            <span className="text-xs text-pos-muted">
                              {t('pos.order.tableLabel', { number: o.tableId })}
                            </span>
                          )}
                        </div>
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="text-sm font-bold text-pos-text">
                            {formatCurrency(o.total ?? 0)}
                          </span>
                          {(onlineOrder || settled) && (
                            <button
                              type="button"
                              onClick={(e) => void handleOpenReceipt(e, o)}
                              className="h-8 px-3 rounded-lg bg-white/10 border border-pos-border text-pos-text text-xs font-semibold hover:bg-white/20 inline-flex items-center gap-1.5 transition-colors"
                            >
                              <ReceiptText className="w-3.5 h-3.5" aria-hidden="true" />
                              {t('orders.receipt')}
                            </button>
                          )}
                          {!reopenMode && nextStatus && (
                            <button
                              type="button"
                              disabled={updatingStatus === String(o.id)}
                              onClick={(e) => void handleAdvanceStatus(e, o, nextStatus)}
                              className="h-8 px-3 rounded-lg bg-emerald-500/20 border border-emerald-500/40 text-emerald-300 text-xs font-semibold hover:bg-emerald-500/30 disabled:opacity-50 transition-colors"
                            >
                              {updatingStatus === String(o.id) ? '...' : kitchenLabels[nextStatus]}
                            </button>
                          )}
                          {reopenMode && o.status === 'paid' && (
                            <button
                              type="button"
                              disabled={reopening === String(o.id)}
                              onClick={(e) => void handleReopen(e, o)}
                              className="h-8 px-3 rounded-lg bg-amber-500/20 border border-amber-500/40 text-amber-300 text-xs font-semibold hover:bg-amber-500/30 disabled:opacity-50 transition-colors"
                            >
                              {reopening === String(o.id) ? '...' : t('orders.reopen')}
                            </button>
                          )}
                          {!reopenMode && canRefund && isRefundable(o) && (
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                navigate(`/refund/${o.id}`);
                              }}
                              className="h-8 px-3 rounded-lg bg-destructive/15 border border-destructive/30 text-destructive text-xs font-semibold hover:bg-destructive/25 inline-flex items-center gap-1.5 transition-colors"
                            >
                              <Undo2 className="pos-directional-icon w-3.5 h-3.5" aria-hidden="true" />
                              {t('orders.refund')}
                            </button>
                          )}
                          {!reopenMode && isVoidable(o.status as OrderStatus) && (
                            <button
                              type="button"
                              disabled={voiding === String(o.id)}
                              onClick={(e) => void handleVoid(e, o)}
                              className="h-8 px-3 rounded-lg bg-red-500/15 border border-red-500/30 text-red-400 text-xs font-semibold hover:bg-red-500/25 disabled:opacity-50 transition-colors"
                            >
                              {voiding === String(o.id) ? '...' : t('orders.void')}
                            </button>
                          )}
                        </div>
                      </div>
                      <div className="mt-1 space-y-1">
                        <div className="text-[11px] text-pos-muted">{formatDate(o.createdAt ?? '', i18n.language)}</div>
                        {preview && <div className="text-xs text-pos-muted truncate">{preview}</div>}
                      </div>
                      {!reopenMode && takesDriver(o) && (
                        <div className="mt-2 flex flex-wrap items-center gap-2 text-xs text-pos-text">
                          <Bike className="h-4 w-4 shrink-0 text-pos-muted" aria-hidden="true" />
                          <span className="min-w-0 break-words">
                            {driverId(o)
                              ? t('orders.driver.label', { name: o.driverName || driverId(o) })
                              : driverLocation(o)
                                ? t('orders.driver.unset')
                                : t('orders.driver.noLocation')}
                          </span>
                          {driverLocation(o) && (
                            <button
                              type="button"
                              aria-label={
                                driverId(o)
                                  ? t('orders.driver.changeFor', { order: orderLabel(o) })
                                  : t('orders.driver.pickFor', { order: orderLabel(o) })
                              }
                              onClick={(e) => {
                                e.stopPropagation();
                                setDriverTarget(o);
                              }}
                              className="h-9 px-3 rounded-lg bg-white/10 border border-pos-border text-pos-text text-xs font-semibold hover:bg-white/20 transition-colors"
                            >
                              {driverId(o) ? t('orders.driver.change') : t('orders.driver.pick')}
                            </button>
                          )}
                        </div>
                      )}
                      <OrderNotes {...parseOrderNotes(o.notes)} items={o.items} className="mt-2" />
                    </li>
                  );
                })}
              </ul>
              {view === 'past' && (
                <div className="flex items-center justify-between gap-3 pt-2 text-xs text-pos-muted">
                  <span>
                    {total > 0
                      ? t('orders.pagination.range', { page, start: pageStart, end: pageEnd, total })
                      : t('orders.pagination.page', { page })}
                  </span>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      disabled={page <= 1}
                      onClick={() => setPage((value) => Math.max(1, value - 1))}
                      className="h-9 px-3 rounded-lg bg-white/8 text-pos-text disabled:opacity-40 inline-flex items-center gap-1.5"
                    >
                      <ChevronLeft className="pos-directional-icon h-4 w-4" aria-hidden="true" />
                      {t('orders.pagination.prev')}
                    </button>
                    <button
                      type="button"
                      disabled={!hasMore}
                      onClick={() => setPage((value) => value + 1)}
                      className="h-9 px-3 rounded-lg bg-white/8 text-pos-text disabled:opacity-40 inline-flex items-center gap-1.5"
                    >
                      {t('orders.pagination.next')}
                      <ChevronRight className="pos-directional-icon h-4 w-4" aria-hidden="true" />
                    </button>
                  </div>
                </div>
              )}
            </>
          )}
        </div>
      </div>
      {activeReceipt && receiptNumbers && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={t('orders.receiptDialog.label', { number: receiptNumbers.short })}
          onClick={() => setActiveReceipt(null)}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-md rounded-2xl bg-pos-card border border-pos-border p-5 space-y-4 max-h-[90vh] overflow-y-auto"
          >
            <div className="flex items-center justify-between gap-2">
              <h2 className="flex items-baseline gap-2 min-w-0 text-base font-bold text-pos-text">
                <span>{t('orders.receiptDialog.title', { number: receiptNumbers.short })}</span>
                {receiptNumbers.full !== receiptNumbers.short && (
                  <span className="text-[11px] font-normal text-pos-muted truncate">
                    {receiptNumbers.full}
                  </span>
                )}
              </h2>
              <button
                type="button"
                aria-label={t('orders.receiptDialog.close')}
                onClick={() => setActiveReceipt(null)}
                className="w-8 h-8 rounded-lg bg-white/8 hover:bg-white/15 flex items-center justify-center text-pos-muted hover:text-pos-text"
              >
                <X className="w-4 h-4" aria-hidden="true" />
              </button>
            </div>
            {activeReceipt.paymentStatus && activeReceipt.paymentStatus !== 'paid' && (
              <p role="status" className="text-center text-sm font-semibold text-amber-500">
                {activeReceipt.paymentStatus === 'unpaid'
                  ? t('orders.receiptDialog.unpaid')
                  : activeReceipt.paymentStatus === 'partial'
                    ? t('orders.receiptDialog.partlyPaid', {
                        amount: formatCurrency(receiptBalanceDue(activeReceipt)),
                      })
                    : t('orders.receiptDialog.refunded')}
              </p>
            )}
            {loadingReceipt ? (
              <p className="text-center text-xs text-pos-muted py-4">{t('orders.receiptDialog.loading')}</p>
            ) : (
              <div id="order-receipt-target">
                <ReceiptPreview receipt={activeReceipt} businessName={businessName} />
              </div>
            )}
            <div className="flex flex-wrap gap-2">
              <PrintButton targetId="order-receipt-target" className="h-10 px-4 text-xs" />
              {canRefund && receiptOrder && isRefundable(receiptOrder) && (
                <button
                  type="button"
                  onClick={() => navigate(`/refund/${receiptOrder.id}`)}
                  className="h-10 px-4 rounded-lg bg-destructive/15 border border-destructive/30 text-destructive text-xs font-semibold hover:bg-destructive/25 inline-flex items-center gap-1.5"
                >
                  <Undo2 className="pos-directional-icon w-3.5 h-3.5" aria-hidden="true" />
                  {t('orders.refund')}
                </button>
              )}
              <input
                type="email"
                value={receiptEmail}
                onChange={(e) => setReceiptEmail(e.target.value)}
                placeholder={t('receipts.emailPlaceholder')}
                className="flex-1 min-w-[140px] h-10 px-3 rounded-lg bg-white/8 border border-pos-border text-xs text-pos-text outline-none focus:border-white/25"
              />
              <button
                type="button"
                onClick={() => void handleEmailReceipt()}
                disabled={!receiptEmail.trim() || emailingReceipt}
                className="h-10 px-4 rounded-lg bg-white/10 text-pos-text text-xs font-semibold hover:bg-white/20 disabled:opacity-50"
              >
                {emailingReceipt ? t('receipts.sending') : t('receipts.email')}
              </button>
            </div>
          </div>
        </div>
      )}
      {driverTarget && driverLocation(driverTarget) && (
        <DriverPicker
          key={driverTarget.id}
          order={orderLabel(driverTarget)}
          locationId={driverLocation(driverTarget) ?? 0}
          current={{ userId: driverId(driverTarget), name: driverTarget.driverName ?? '' }}
          save={(userId) =>
            orderClient.setOrderDriver({
              orderId: String(driverTarget.id),
              driverUserId: userId || '0',
            })
          }
          onSaved={(saved) => applyDriver(driverTarget, saved.driverUserId, saved.driverName)}
          onClose={(stale) => {
            setDriverTarget(null);
            if (stale) void loadOrders();
          }}
        />
      )}
      <ConfirmModal
        open={voidTarget !== null}
        title={voidTarget ? voidQuestion(voidTarget) : ''}
        confirmText={t('orders.void')}
        danger
        pending={voidTarget !== null && voiding === String(voidTarget.id)}
        confirmDisabled={!choiceReady(voidChoice)}
        onConfirm={() => void confirmVoid()}
        onCancel={() => setVoidTarget(null)}
      >
        {voidTarget ? (
          <ReasonPicker
            kind="void"
            value={voidChoice}
            onChange={setVoidChoice}
            disabled={voiding === String(voidTarget.id)}
          />
        ) : null}
      </ConfirmModal>
    </ScreenLayout>
  );
};

export default OrdersScreen;
