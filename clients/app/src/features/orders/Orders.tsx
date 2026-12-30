import { canEffectiveAccess } from '@voxire/permissions';
import { useUserStore } from '../../shared/stores/userStore';
import { GuideBeside } from '../../shared/components/GuideBeside';
import React, { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { HelmetContainer } from '@voxire/components';
import { Trans, useTranslation } from 'react-i18next';
import { ShoppingBag, Clock, CheckCircle2, Loader2, Info } from 'lucide-react';
import { ConfirmDialog } from '../../shared/components/dash/ConfirmDialog';
import { EmptyState } from '../../shared/components/dash/EmptyState';
import {
  useCancelOrder,
  useOrders,
  useUpdateOrderStatus,
  type HubOrder,
} from '../../shared/hooks/queries/useOrders';
import { useTapRest } from '../../shared/hooks/useTapRest';
import { mustRefundFirst } from '../../shared/schemas/orders';
import { formatMoney } from '../../shared/lib/money';
import { cn } from '../../shared/lib/utils';
import {
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Tabs,
  TabsList,
  TabsTrigger,
  Table,
  TableHeader,
  TableBody,
  TableRow,
  TableHead,
  TableCell,
  Badge,
  type BadgeVariant,
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '../../shared/components/ui';

type OrderTab = 'all' | 'pending' | 'in_progress' | 'completed';

type OrderServerStatus =
  | 'pending'
  | 'confirmed'
  | 'preparing'
  | 'ready'
  | 'served'
  | 'paid'
  | 'completed'
  | 'cancelled'
  | 'refunded'
  | 'voided'
  | 'held';

const PAGE_SIZE = 50;

const IN_PROGRESS_STATUSES = new Set<OrderServerStatus>([
  'confirmed',
  'preparing',
  'ready',
  'served',
  'held',
]);
const COMPLETED_STATUSES = new Set<OrderServerStatus>([
  'paid',
  'completed',
  'cancelled',
  'refunded',
  'voided',
]);

const statusBadgeVariant: Record<string, BadgeVariant> = {
  pending: 'warning',
  confirmed: 'default',
  preparing: 'default',
  ready: 'secondary',
  served: 'secondary',
  held: 'warning',
  paid: 'success',
  completed: 'success',
  cancelled: 'destructive',
  refunded: 'destructive',
  voided: 'destructive',
};

const statusLabel: Record<string, string> = {
  pending: 'Pending',
  confirmed: 'Confirmed',
  preparing: 'Preparing',
  ready: 'Ready',
  served: 'Served',
  held: 'Held',
  paid: 'Paid',
  completed: 'Completed',
  cancelled: 'Cancelled',
  voided: 'Voided',
};

const tabIcons: Record<string, React.ReactNode> = {
  pending: <Clock size={13} />,
  in_progress: <Loader2 size={13} />,
  completed: <CheckCircle2 size={13} />,
};

function orderBucket(status: string): Exclude<OrderTab, 'all'> | null {
  if (status === 'pending') return 'pending';
  if (IN_PROGRESS_STATUSES.has(status as OrderServerStatus)) return 'in_progress';
  if (COMPLETED_STATUSES.has(status as OrderServerStatus)) return 'completed';
  return null;
}

function formatStatus(status: string): string {
  return statusLabel[status] || status.replace(/_/g, ' ');
}

const nextOrderStatus: Partial<
  Record<OrderServerStatus, { status: OrderServerStatus; label: string }>
> = {
  pending: { status: 'confirmed', label: 'Confirm order' },
  confirmed: { status: 'preparing', label: 'Start preparing' },
  preparing: { status: 'ready', label: 'Mark ready' },
  ready: { status: 'served', label: 'Mark served' },
};

const OrdersEmptyRow: React.FC<{ label: string; onRefresh: () => void }> = ({
  label,
  onRefresh,
}) => {
  const { t } = useTranslation();
  return (
    <TableRow className="block sm:table-row">
      <TableCell colSpan={7} className="block sm:table-cell">
        <EmptyState
          icon={ShoppingBag}
          title={
            label ? t('orders.emptyTitleFiltered', { status: label }) : t('orders.emptyTitleAll')
          }
          description={t('orders.emptyDescription')}
          action={{ label: t('common.refresh'), onClick: onRefresh }}
        />
      </TableCell>
    </TableRow>
  );
};

function formatTime(iso: string): string {
  if (!iso) return '';
  const d = new Date(iso);
  return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

type OrderItemWithTotal = HubOrder['items'][number] & { total?: number };

function formatOrderItemTotal(item: OrderItemWithTotal): string {
  const total = Number(item.total);
  return formatMoney(Number.isFinite(total) ? total : item.price * item.quantity);
}

const cardLine = 'flex items-start justify-between gap-4 px-0 py-1 sm:table-cell sm:px-5 sm:py-4';

const PhoneLabel: React.FC<{ children: string }> = ({ children }) => (
  <span className="shrink-0 text-xs text-[var(--dash-text-dim)] sm:hidden">{children}</span>
);

const OrdersTable: React.FC<{
  orders: HubOrder[];
  emptyLabel: string;
  onSelectOrder: (order: HubOrder, view: HTMLButtonElement) => void;
  onRefresh: () => void;
  page: number;
  hasNextPage: boolean;
  onPageChange: (page: number) => void;
}> = ({ orders, emptyLabel, onSelectOrder, onRefresh, page, hasNextPage, onPageChange }) => {
  const { t } = useTranslation();
  const showPagination = hasNextPage || page > 1;

  return (
    <>
      <Table className="block sm:table">
        <TableHeader className="hidden sm:table-header-group">
          <TableRow>
            <TableHead>{t('orders.columns.order')}</TableHead>
            <TableHead>{t('orders.columns.customer')}</TableHead>
            <TableHead>{t('orders.columns.subtotal')}</TableHead>
            <TableHead>{t('orders.columns.total')}</TableHead>
            <TableHead>{t('orders.columns.status')}</TableHead>
            <TableHead>{t('orders.columns.time')}</TableHead>
            <TableHead className="text-end">{t('orders.columns.actions')}</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody className="block sm:table-row-group">
          {orders.length === 0 ? (
            <OrdersEmptyRow label={emptyLabel} onRefresh={onRefresh} />
          ) : (
            orders.map((order) => (
              <TableRow key={order.id} className="block px-2 py-3 sm:table-row">
                <TableCell className={cn(cardLine, 'text-xs')}>
                  <PhoneLabel>{t('orders.columns.order')}</PhoneLabel>
                  <span dir="ltr" className="font-mono">
                    #{order.id}
                  </span>
                </TableCell>
                <TableCell className={cardLine}>
                  <PhoneLabel>{t('orders.columns.customer')}</PhoneLabel>
                  <span className="min-w-0 break-words text-end">
                    <span dir="auto">{order.customerName || order.customerEmail || '-'}</span>
                  </span>
                </TableCell>
                <TableCell className={cardLine}>
                  <PhoneLabel>{t('orders.columns.subtotal')}</PhoneLabel>
                  <span dir="ltr">{formatMoney(order.subtotal)}</span>
                </TableCell>
                <TableCell className={cardLine}>
                  <PhoneLabel>{t('orders.columns.total')}</PhoneLabel>
                  <span dir="ltr">{formatMoney(order.total)}</span>
                </TableCell>
                <TableCell className={cardLine}>
                  <PhoneLabel>{t('orders.columns.status')}</PhoneLabel>
                  <Badge variant={statusBadgeVariant[order.status] || 'outline'}>
                    {formatStatus(order.status)}
                  </Badge>
                </TableCell>
                <TableCell className={cn(cardLine, 'text-gray-400 text-xs')}>
                  <PhoneLabel>{t('orders.columns.time')}</PhoneLabel>
                  <span dir="auto">{formatTime(order.createdAt)}</span>
                </TableCell>
                <TableCell className={cn(cardLine, 'items-center sm:text-end')}>
                  <PhoneLabel>{t('orders.columns.actions')}</PhoneLabel>
                  <Button
                    variant="ghost"
                    size="sm"
                    className="border-[var(--dash-border)] sm:border-transparent"
                    onClick={(event) => onSelectOrder(order, event.currentTarget)}
                  >
                    View
                  </Button>
                </TableCell>
              </TableRow>
            ))
          )}
        </TableBody>
      </Table>
      {showPagination && (
        <div
          className="flex flex-wrap items-center justify-between gap-3 border-t px-4 py-3 text-xs"
          style={{ borderColor: 'var(--dash-border)', color: 'var(--dash-text-muted)' }}
        >
          <span>Page {page}</span>
          <div className="flex items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              onClick={() => onPageChange(Math.max(1, page - 1))}
              disabled={page <= 1}
              aria-label={t('common.pagination.previous')}
            >
              {t('common.pagination.previous')}
            </Button>
            <Button
              variant="outline"
              size="sm"
              onClick={() => onPageChange(page + 1)}
              disabled={!hasNextPage}
              aria-label={t('common.pagination.next')}
            >
              {t('common.pagination.next')}
            </Button>
          </div>
        </div>
      )}
    </>
  );
};

/** `Trans` puts it into the sentence, so the number keeps its order in Arabic. */
const OrderNumber: React.FC<{ id: string }> = ({ id }) => <span dir="ltr">#{id}</span>;

/** Neither a tap nor the Tab key scrolls a half hidden tab fully into the strip. */
const showWholeTab = ({ target }: React.SyntheticEvent): void => {
  if (!(target instanceof Element)) return;
  target.closest('[role="tab"]')?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
};

const Orders: React.FC = () => {
  const access = useUserStore((state) => state.user?.effectiveAccess);
  const canUpdateOrders =
    canEffectiveAccess(access, 'menu:menus:edit') ||
    (canEffectiveAccess(access, 'pos:orders:create') &&
      Boolean(
        access?.apps.some(
          (app) =>
            app.appId === 'pos' &&
            app.licensed &&
            app.hasAccess &&
            (access.isOwner || access.isAdmin || Object.keys(app.permissionScopes).length > 0)
        )
      ));
  const { t } = useTranslation();
  const [tab, setTab] = useState<OrderTab>('all');
  const [page, setPage] = useState(1);
  const [selectedOrder, setSelectedOrder] = useState<HubOrder | null>(null);
  const {
    data: ordersPage,
    isLoading,
    isError,
    refetch,
  } = useOrders({
    limit: PAGE_SIZE,
    offset: (page - 1) * PAGE_SIZE,
  });
  // Accept a legacy cached array while the page-shaped adapter is active; the
  // live hook now always supplies the metadata-bearing object.
  const allOrders = useMemo(
    () => (Array.isArray(ordersPage) ? ordersPage : (ordersPage?.orders ?? [])),
    [ordersPage]
  );
  const updateStatusMutation = useUpdateOrderStatus();
  const cancelMutation = useCancelOrder();
  const [askingToCancel, setAskingToCancel] = useState(false);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const viewRef = useRef<HTMLButtonElement>(null);
  const tabsRef = useRef<HTMLDivElement>(null);
  const statusTapRest = useTapRest();
  useLayoutEffect(() => {
    statusTapRest.start();
  }, [selectedOrder?.id, selectedOrder?.status, statusTapRest]);

  const handleStatusUpdate = (newStatus: OrderServerStatus) => {
    if (!selectedOrder) return;
    if (statusTapRest.isResting()) return;
    updateStatusMutation.mutate(
      { id: selectedOrder.id, status: newStatus },
      {
        onSuccess: () => {
          // Another order may be open by the time the answer comes.
          setSelectedOrder((prev) =>
            prev?.id === selectedOrder.id ? { ...prev, status: newStatus } : prev
          );
        },
      }
    );
  };

  const cancelSelectedOrder = async (): Promise<void> => {
    if (!selectedOrder) return;
    const { id, status: seenStatus } = selectedOrder;
    try {
      const now = await cancelMutation.mutateAsync({ id, seenStatus });
      setSelectedOrder((prev) => (prev?.id === id ? { ...prev, ...now } : prev));
    } catch {
      // The mutation shows the error, and the order stays as it was.
    }
  };

  const pendingOrders = useMemo(
    () => allOrders.filter((o) => orderBucket(o.status) === 'pending'),
    [allOrders]
  );
  const inProgressOrders = useMemo(
    () => allOrders.filter((o) => orderBucket(o.status) === 'in_progress'),
    [allOrders]
  );
  const completedOrders = useMemo(
    () => allOrders.filter((o) => orderBucket(o.status) === 'completed'),
    [allOrders]
  );
  const hasNextPage = Array.isArray(ordersPage)
    ? allOrders.length >= PAGE_SIZE
    : (ordersPage?.hasMore ?? false);

  const ordersForTab: Record<OrderTab, HubOrder[]> = {
    all: allOrders,
    pending: pendingOrders,
    in_progress: inProgressOrders,
    completed: completedOrders,
  };
  const selectedStatus = selectedOrder?.status as OrderServerStatus | undefined;
  const nextAction = selectedStatus ? nextOrderStatus[selectedStatus] : undefined;
  const isOpen =
    selectedStatus === 'pending' ||
    selectedStatus === 'confirmed' ||
    selectedStatus === 'preparing' ||
    selectedStatus === 'ready';
  const refundFirst = mustRefundFirst(selectedOrder?.paymentStatus ?? '');

  if (isLoading) {
    return (
      <div className="space-y-6">
        <div>
          <GuideBeside guide="menu.orders" className="min-h-11 gap-4 pe-4">
            <h1 className="text-xl font-bold" style={{ color: 'var(--dash-text)' }}>
              Orders
            </h1>
          </GuideBeside>
        </div>
        <div
          className="rounded-xl p-8 flex items-center justify-center"
          style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
        >
          <Loader2 size={20} className="animate-spin" style={{ color: 'var(--dash-text-dim)' }} />
        </div>
      </div>
    );
  }

  if (isError) {
    return (
      <div className="space-y-6">
        <div>
          <GuideBeside guide="menu.orders" className="min-h-11 gap-4 pe-4">
            <h1 className="text-xl font-bold" style={{ color: 'var(--dash-text)' }}>
              Orders
            </h1>
          </GuideBeside>
        </div>
        <div
          className="rounded-xl p-8 flex flex-col items-center justify-center gap-2"
          style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
        >
          <ShoppingBag size={28} style={{ color: 'var(--dash-text-dim)' }} />
          <p className="text-sm" style={{ color: 'var(--dash-text-muted)' }}>
            Failed to load orders. Please refresh.
          </p>
          <Button size="sm" variant="outline" onClick={() => void refetch()}>
            Refresh
          </Button>
        </div>
      </div>
    );
  }

  return (
    <>
      <HelmetContainer title="Orders · rtylr" />
      <div className="space-y-6">
        {/* Header */}
        <div>
          <GuideBeside guide="menu.orders" className="min-h-11 gap-4 pe-4">
            <h1 className="text-xl font-bold" style={{ color: 'var(--dash-text)' }}>
              Orders
            </h1>
          </GuideBeside>
          <p className="text-sm mt-0.5" style={{ color: 'var(--dash-text-muted)' }}>
            Incoming orders from your customer menus
          </p>
        </div>

        {/* POS info banner */}
        <div
          className="flex items-start gap-3 rounded-xl p-4"
          style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
        >
          <Info size={16} className="shrink-0 mt-0.5" style={{ color: '#4583C4' }} />
          <div>
            <p className="text-sm font-medium" style={{ color: 'var(--dash-text)' }}>
              Orders are placed by customers
            </p>
            <p className="text-sm mt-0.5" style={{ color: 'var(--dash-text-muted)' }}>
              Orders come in when customers scan your QR code or visit your menu link. Staff orders
              are created through your POS system.
            </p>
          </div>
        </div>

        {/* Stats */}
        <p className="text-xs" style={{ color: 'var(--dash-text-dim)' }}>
          Status counts for the current page.
        </p>
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
          {[
            {
              label: 'Pending',
              count: pendingOrders.length,
              icon: Clock,
            },
            {
              label: 'In Progress',
              count: inProgressOrders.length,
              icon: Loader2,
            },
            {
              label: 'Completed',
              count: completedOrders.length,
              icon: CheckCircle2,
            },
          ].map(({ label, count, icon: Icon }) => (
            <div
              key={label}
              className="rounded-xl p-4 flex items-center justify-between"
              style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
            >
              <div className="flex items-center gap-2">
                <Icon size={16} style={{ color: 'var(--dash-text-muted)' }} />
                <span className="text-sm font-medium" style={{ color: 'var(--dash-text-muted)' }}>
                  {label}
                </span>
              </div>
              <span className="text-2xl font-bold" style={{ color: 'var(--dash-text)' }}>
                {count}
              </span>
            </div>
          ))}
        </div>

        {/* Tabs */}
        <Card>
          <CardHeader className="pb-3">
            <div
              ref={tabsRef}
              className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between sm:gap-0"
            >
              <GuideBeside guide="menu.orders.tabs" className="min-h-11 gap-4 pe-4">
                <CardTitle>All Orders</CardTitle>
              </GuideBeside>
              <Tabs
                value={tab}
                onValueChange={(v) => {
                  setTab(v as OrderTab);
                  setPage(1);
                  setSelectedOrder(null);
                }}
              >
                <TabsList
                  className="max-w-full scroll-px-8 overflow-x-auto sm:overflow-visible [&>button]:shrink-0"
                  onClick={showWholeTab}
                  onKeyUp={showWholeTab}
                >
                  <TabsTrigger value="all">All</TabsTrigger>
                  <TabsTrigger value="pending">
                    <span className="flex items-center gap-1.5">{tabIcons.pending} Pending</span>
                  </TabsTrigger>
                  <TabsTrigger value="in_progress">
                    <span className="flex items-center gap-1.5">
                      {tabIcons.in_progress} In Progress
                    </span>
                  </TabsTrigger>
                  <TabsTrigger value="completed">
                    <span className="flex items-center gap-1.5">
                      {tabIcons.completed} Completed
                    </span>
                  </TabsTrigger>
                </TabsList>
              </Tabs>
            </div>
          </CardHeader>
          <CardContent className="pt-0">
            <OrdersTable
              orders={ordersForTab[tab]}
              emptyLabel={tab === 'all' ? '' : tab.replace('_', ' ')}
              onSelectOrder={(order, view) => {
                viewRef.current = view;
                setSelectedOrder(order);
              }}
              onRefresh={() => void refetch()}
              page={page}
              hasNextPage={hasNextPage}
              onPageChange={(nextPage) => {
                setPage(Math.max(1, nextPage));
                setSelectedOrder(null);
              }}
            />
          </CardContent>
        </Card>
      </div>

      {/* Order Detail Modal */}
      <Dialog open={!!selectedOrder} onOpenChange={(open) => !open && setSelectedOrder(null)}>
        <DialogContent
          className="max-w-md"
          onOpenAutoFocus={(event) => {
            // The first control is the one that cancels, so it must not take the first focus.
            if (!closeRef.current) return;
            event.preventDefault();
            closeRef.current.focus();
          }}
          onCloseAutoFocus={(event) => {
            // A new status can take the order out of the open tab, and its View button with it.
            const back = viewRef.current?.isConnected
              ? viewRef.current
              : tabsRef.current?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
            if (!back) return;
            event.preventDefault();
            back.focus();
          }}
        >
          {selectedOrder && (
            <div className="space-y-4">
              <DialogHeader>
                <div className="flex items-center justify-between gap-3 pe-6">
                  <DialogTitle>Order #{selectedOrder.id}</DialogTitle>
                  <Badge variant={statusBadgeVariant[selectedOrder.status] || 'outline'}>
                    {formatStatus(selectedOrder.status)}
                  </Badge>
                </div>
              </DialogHeader>

              <div className="space-y-2 px-6 text-sm" style={{ color: 'var(--dash-text-muted)' }}>
                <div
                  className="flex justify-between gap-4 border-b pb-2"
                  style={{ borderColor: 'var(--dash-border)' }}
                >
                  <span>Customer</span>
                  <span
                    className="min-w-0 break-words text-end font-medium"
                    style={{ color: 'var(--dash-text)' }}
                  >
                    <span dir="auto">
                      {selectedOrder.customerName || selectedOrder.customerEmail || 'Guest'}
                    </span>
                  </span>
                </div>
                <div
                  className="flex justify-between gap-4 border-b pb-2"
                  style={{ borderColor: 'var(--dash-border)' }}
                >
                  <span>Subtotal</span>
                  <span dir="ltr" className="font-medium" style={{ color: 'var(--dash-text)' }}>
                    {formatMoney(selectedOrder.subtotal)}
                  </span>
                </div>
                <div
                  className="flex justify-between gap-4 border-b pb-2"
                  style={{ borderColor: 'var(--dash-border)' }}
                >
                  <GuideBeside guide="menu.orders.totals" className="min-h-11 gap-4 pe-4">
                    <span>Total</span>
                  </GuideBeside>
                  <span
                    dir="ltr"
                    className="font-bold text-base"
                    style={{ color: 'var(--dash-text)' }}
                  >
                    {formatMoney(selectedOrder.total)}
                  </span>
                </div>
                <div className="flex justify-between gap-4 pt-1 text-xs">
                  <span>Placed At</span>
                  <span dir="auto">{new Date(selectedOrder.createdAt).toLocaleString()}</span>
                </div>
              </div>

              {selectedOrder.items && selectedOrder.items.length > 0 && (
                <div
                  className="mx-6 space-y-2 border-t pt-2"
                  style={{ borderColor: 'var(--dash-border)' }}
                >
                  <h4 className="text-xs font-semibold text-primary">Line Items</h4>
                  <div className="space-y-1.5 max-h-40 overflow-y-auto pe-1">
                    {selectedOrder.items.map((item, idx) => (
                      <div
                        key={item.id || idx}
                        className="flex justify-between items-center gap-3 text-xs p-2 rounded-lg"
                        style={{ background: 'var(--dash-hover)' }}
                      >
                        <div className="min-w-0 break-words">
                          <span dir="auto" className="font-medium text-primary">
                            {item.name}
                          </span>
                          <span className="ms-2 inline-block text-[var(--dash-text-dim)]">
                            x{item.quantity}
                          </span>
                        </div>
                        <span dir="ltr" className="shrink-0 font-semibold text-primary">
                          {formatOrderItemTotal(item)}
                        </span>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {isOpen && refundFirst && (
                <p className="mx-6 break-words text-sm text-[var(--dash-text-muted)]">
                  {t('orders.cancel.refundFirst')}
                </p>
              )}

              <DialogFooter>
                {isOpen && !refundFirst && (
                  <Button
                    ref={cancelRef}
                    variant="destructive"
                    size="sm"
                    disabled={updateStatusMutation.isPending}
                    onClick={() => {
                      if (!statusTapRest.isResting()) setAskingToCancel(true);
                    }}
                  >
                    Cancel Order
                  </Button>
                )}
                {nextAction && (
                  <GuideBeside
                    guide="menu.orders.advance"
                    enabled={canUpdateOrders}
                    className="min-h-11 gap-4 pe-4"
                  >
                    <Button
                      variant="default"
                      size="sm"
                      disabled={updateStatusMutation.isPending}
                      onClick={() => handleStatusUpdate(nextAction.status)}
                    >
                      {nextAction.label}
                    </Button>
                  </GuideBeside>
                )}
                <Button
                  ref={closeRef}
                  variant="outline"
                  size="sm"
                  onClick={() => setSelectedOrder(null)}
                >
                  Close
                </Button>
              </DialogFooter>
            </div>
          )}
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        guide="menu.orders.cancel"
        guideEnabled={canUpdateOrders}
        open={askingToCancel && !!selectedOrder}
        onOpenChange={(open) => {
          setAskingToCancel(open);
          // Closing uncovers the status buttons again.
          statusTapRest.start();
        }}
        title={
          <Trans
            i18nKey="orders.cancel.title"
            components={{ number: <OrderNumber id={selectedOrder?.id ?? ''} /> }}
          />
        }
        description={t('orders.cancel.description')}
        cancelLabel={t('orders.cancel.keep')}
        confirmLabel={t('orders.cancel.confirm')}
        destructive
        guardTaps
        isLoading={cancelMutation.isPending}
        onConfirm={cancelSelectedOrder}
        onCloseAutoFocus={(event) => {
          // An order that is cancelled or moved on has no cancel button any more.
          const back = cancelRef.current ?? closeRef.current;
          if (!back) return;
          event.preventDefault();
          back.focus();
        }}
      />
    </>
  );
};

export default Orders;
