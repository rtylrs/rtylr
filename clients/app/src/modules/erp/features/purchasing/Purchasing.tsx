import React, { useCallback, useMemo, useState } from 'react';
import { motion, type Variants } from 'motion/react';
import { Plus } from 'lucide-react';
import { Link, useNavigate } from '@tanstack/react-router';
import { HelmetContainer } from '@voxire/components';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import {
  type PurchaseOrder,
  usePurchaseOrders,
  useCreatePurchaseOrder,
  fetchPurchaseOrderExport,
  useAllPurchaseOrders,
} from './usePurchaseOrders';
import * as purchaseOrderQueries from './usePurchaseOrders';
import {
  getPurchaseOrderStatusCounts,
  purchaseOrderLabel,
  purchaseOrderStatusFilter,
  type PurchaseOrderFilter,
  type PurchaseOrderStatusCard,
} from './purchaseOrderStatusUtils';
import PurchaseOrderStatusBadge, {
  purchaseOrderStatusLabel,
  purchaseOrderStatusStyle,
} from './PurchaseOrderStatusBadge';
import PurchaseOrderActions from './PurchaseOrderActions';
import PurchaseOrderLineFields, { EMPTY_LINE, type LineDraft } from './PurchaseOrderLineFields';
import { useSuppliers } from '../suppliers/useSuppliers';
import { useAllProducts } from '../products/useProducts';
import PrintPOButton from '../../shared/components/PrintPOButton';
import ExportButton from '../../shared/components/ExportButton';
import PaginationControls from '../../shared/components/PaginationControls';
import { toast } from 'sonner';
import { apiErrorMessage } from '../../shared/lib/apiErrorMessage';
import { toIsoDate } from '../../shared/lib/dateUtils';
import { formatCurrency, formatDate } from '../../shared/lib/format';
import { useErpCurrency } from '../../shared/hooks/useErpCurrency';
import { useExchangeRates } from '../../../../shared/hooks/queries/useCurrencies';
import { pageTitle } from '../../shared/lib/pageTitle';
import { routeLabels } from '../../shared/lib/routeLabels';
import { useTranslation } from 'react-i18next';

const ACCENT = 'var(--erp-accent)';

const containerVariants: Variants = {
  hidden: {},
  show: { transition: { staggerChildren: 0.06 } },
};

const itemVariants: Variants = {
  hidden: { opacity: 0, y: 10 },
  show: { opacity: 1, y: 0, transition: { duration: 0.2, ease: 'easeOut' } },
};

const columns = ['order', 'supplier', 'expected', 'items', 'total', 'status', 'actions'] as const;

const SkeletonTableRow: React.FC = () => (
  <div
    className="grid px-4 py-3 items-center gap-2"
    style={{ gridTemplateColumns: '1fr 1.5fr 1fr 0.6fr 0.9fr 1fr 1.2fr' }}
  >
    {Array.from({ length: 7 }).map((_, i) => (
      <div
        key={i}
        className="h-3 rounded animate-pulse"
        style={{ background: 'var(--hub-border)', opacity: 0.6 }}
      />
    ))}
  </div>
);

const emptyPurchaseOrderDetail = {
  data: null,
  isLoading: false,
  isError: false,
} as ReturnType<typeof purchaseOrderQueries.usePurchaseOrder>;

function usePurchaseOrderIfAvailable(
  id: string | undefined
): ReturnType<typeof purchaseOrderQueries.usePurchaseOrder> {
  // List-only consumers may provide the list hook without the detail hook.
  const detailHook = Object.prototype.hasOwnProperty.call(purchaseOrderQueries, 'usePurchaseOrder')
    ? purchaseOrderQueries.usePurchaseOrder
    : undefined;
  return detailHook ? detailHook(id) : emptyPurchaseOrderDetail;
}

const PurchaseOrderItemCount: React.FC<{ order: PurchaseOrder }> = ({ order }) => {
  const { t } = useTranslation();
  const detailQuery = usePurchaseOrderIfAvailable(order.id ?? undefined);
  const detailItems = detailQuery.data?.items;
  const listItems = order.items;

  if (detailQuery.isLoading && !listItems?.length) {
    return <span style={{ color: 'var(--hub-text-dim)' }}>…</span>;
  }
  if (detailQuery.isError || (!detailQuery.data && !listItems?.length)) {
    return (
      <span title={t('erp.purchasing.itemsUnavailable')} style={{ color: 'var(--hub-text-dim)' }}>
        —
      </span>
    );
  }

  return <span>{(detailItems ?? listItems ?? []).length}</span>;
};

const PurchaseOrderPrintAction: React.FC<{
  order: PurchaseOrder;
  supplierName: string;
  productNameById: ReadonlyMap<string, string>;
  currency: string;
}> = ({ order, supplierName, productNameById, currency }) => {
  const { t } = useTranslation();
  const detailQuery = usePurchaseOrderIfAvailable(order.id ?? undefined);
  const printableOrder = detailQuery.data ?? (order.items?.length ? order : null);

  if (detailQuery.isLoading && !printableOrder) {
    return (
      <span className="text-[10px]" style={{ color: 'var(--hub-text-dim)' }}>
        {t('erpCommon.loading')}
      </span>
    );
  }
  if (!printableOrder) {
    return (
      <span
        className="text-[10px]"
        title={t('erp.purchasing.print.unavailableHint')}
        style={{ color: 'var(--hub-text-dim)' }}
      >
        {t('erp.purchasing.print.unavailable')}
      </span>
    );
  }

  return (
    <PrintPOButton
      order={printableOrder}
      supplierName={supplierName}
      productNameById={productNameById}
      currency={printableOrder.currency || currency}
    />
  );
};

const Purchasing: React.FC = () => {
  const { t } = useTranslation();
  const [page, setPage] = useState(1);
  const [filter, setFilter] = useState<PurchaseOrderFilter>('All');
  const status = purchaseOrderStatusFilter(filter);
  const { data: ordersResult, isLoading } = usePurchaseOrders({ page, status });
  const { data: allOrders = [], isLoading: isLoadingAllOrders } = useAllPurchaseOrders();
  const orders = ordersResult?.purchaseOrders ?? [];
  const hasMore = ordersResult?.hasMore ?? false;
  const navigate = useNavigate();
  const createMut = useCreatePurchaseOrder();
  const { data: supplierResult, isError: suppliersFailed } = useSuppliers();
  const suppliers = supplierResult?.suppliers ?? [];
  // The picker must offer the whole catalog, not the first page of it.
  const { data: productResult, isError: productsFailed } = useAllProducts();
  const products = productResult ?? [];
  const needsSupplier = supplierResult !== undefined && suppliers.length === 0;
  const needsProduct = productResult !== undefined && products.length === 0;
  const catalogFailed = suppliersFailed || productsFailed;
  const productNameById = useMemo(
    () => new Map(products.map((product) => [product.id ?? '', product.name ?? ''])),
    [products]
  );
  const currency = useErpCurrency();
  const canChooseCurrency = useFeatureFlag(FLAG_KEYS.APP_ERP_PURCHASE_CURRENCY);
  const { data: quotes, isLoading: loadingCurrency } = useExchangeRates(canChooseCurrency);
  const [selectedCurrency, setSelectedCurrency] = useState('');
  // Only the rates response names the currency the server checks an order against.
  // The Operations settings fall back to USD, so they must not stand in for it.
  const baseCurrency = quotes?.baseCurrency ?? '';
  const orderCurrency = selectedCurrency || baseCurrency;
  const rates = quotes?.rates ?? [];
  const missingCurrency = canChooseCurrency && !baseCurrency;
  const missingRate =
    canChooseCurrency &&
    orderCurrency !== baseCurrency &&
    !rates.some((quote) => quote.code === orderCurrency && Number(quote.rate) > 0);
  const [showCreate, setShowCreate] = useState(false);
  const [newSupplierId, setNewSupplierId] = useState('');
  const [newPoNumber, setNewPoNumber] = useState('');
  const [newExpectedDelivery, setNewExpectedDelivery] = useState(
    toIsoDate(new Date(Date.now() + 7 * 86400000))
  );
  const [newNotes, setNewNotes] = useState('');
  const [newItems, setNewItems] = useState<LineDraft[]>([{ ...EMPTY_LINE }]);

  const supplierNameById = useMemo(
    () =>
      new Map((supplierResult?.suppliers ?? []).map((supplier) => [supplier.id, supplier.name])),
    [supplierResult?.suppliers]
  );
  const supplierName = useCallback(
    (supplierId: string | undefined) =>
      supplierNameById.get(supplierId) ??
      t('erp.purchasing.supplierFallback', { id: supplierId ?? '' }),
    [supplierNameById, t]
  );

  const filteredOrders = orders;

  const getAllExportable = useCallback(
    () => fetchPurchaseOrderExport(status, supplierName, t('erp.purchasing.itemsUnavailable')),
    [status, supplierName, t]
  );

  const statusCounts = getPurchaseOrderStatusCounts(allOrders);

  const handleCreatePO = async (): Promise<void> => {
    if (!newSupplierId || !newPoNumber.trim()) {
      toast.error(t('erp.purchasing.supplierAndPoRequired'));
      return;
    }
    const validItems = newItems.filter((it) => it.productId && Number(it.quantityOrdered) > 0);
    if (validItems.length === 0) {
      toast.error(t('erp.purchasing.itemRequired'));
      return;
    }
    try {
      await createMut.mutateAsync({
        supplierId: newSupplierId,
        poNumber: newPoNumber.trim(),
        ...(canChooseCurrency && { currency: orderCurrency }),
        taxAmount: 0,
        expectedDelivery: newExpectedDelivery,
        notes: newNotes.trim(),
        items: validItems.map((it) => ({
          productId: it.productId,
          quantityOrdered: Number(it.quantityOrdered),
          unitCost: it.unitCost ? Number(it.unitCost) : 0,
        })),
      });
      toast.success(t('erp.purchasing.draftCreated'));
      setShowCreate(false);
      setNewSupplierId('');
      setNewPoNumber('');
      setSelectedCurrency('');
      setNewExpectedDelivery(toIsoDate(new Date(Date.now() + 7 * 86400000)));
      setNewNotes('');
      setNewItems([{ ...EMPTY_LINE }]);
    } catch (error) {
      toast.error(apiErrorMessage(error, t('erp.purchasing.createFailed')));
    }
  };

  return (
    <motion.div
      variants={containerVariants}
      initial="hidden"
      animate="show"
      className="w-full min-w-0 space-y-5"
    >
      <HelmetContainer title={pageTitle(t(routeLabels['/erp/purchasing'].title))} />
      <motion.div variants={itemVariants} className="flex items-center justify-between">
        <h2 className="text-xl font-semibold" style={{ color: 'var(--hub-text)' }}>
          {t(routeLabels['/erp/purchasing'].title)}
        </h2>
        <div className="flex items-center gap-2">
          <ExportButton data={[]} getData={getAllExportable} filename="purchase-orders.csv" />
          <button
            type="button"
            onClick={() => setShowCreate(true)}
            className="flex items-center gap-2 px-3 py-2 rounded-lg text-sm font-semibold"
            style={{ background: ACCENT, color: 'var(--erp-accent-foreground)' }}
          >
            <Plus size={14} />
            {t('erp.purchasing.newOrder')}
          </button>
        </div>
      </motion.div>

      <motion.div variants={itemVariants} className="grid grid-cols-2 lg:grid-cols-5 gap-3">
        {(Object.entries(statusCounts) as [PurchaseOrderStatusCard, number][]).map(
          ([status, count]) => {
            const sc = purchaseOrderStatusStyle[status];
            if (!sc) return null;
            const Icon = sc.icon;
            const active = filter === status;
            return (
              <button
                type="button"
                key={status}
                onClick={() => {
                  setFilter(active ? 'All' : status);
                  setPage(1);
                }}
                className="flex items-center gap-3 px-4 py-3 rounded-xl transition-all text-left"
                style={{
                  background: 'var(--hub-card)',
                  border: active
                    ? '1px solid color-mix(in srgb, var(--erp-accent) 50%, transparent)'
                    : '1px solid var(--hub-border)',
                }}
              >
                <span
                  className="flex items-center justify-center h-8 w-8 rounded-lg shrink-0"
                  style={{ background: sc.bg }}
                >
                  <Icon size={15} style={{ color: sc.color }} />
                </span>
                <div>
                  <p className="text-lg font-bold" style={{ color: 'var(--hub-text)' }}>
                    {isLoadingAllOrders ? '…' : count}
                  </p>
                  <p className="text-xs" style={{ color: 'var(--hub-text-muted)' }}>
                    {purchaseOrderStatusLabel(t, status)}
                  </p>
                </div>
              </button>
            );
          }
        )}
      </motion.div>

      <motion.div
        variants={itemVariants}
        className="rounded-xl overflow-hidden"
        style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
      >
        <div
          className="grid px-4 py-3"
          style={{
            gridTemplateColumns: '1fr 1.5fr 1fr 0.6fr 0.9fr 1fr 1.2fr',
            borderBottom: '1px solid var(--hub-border)',
          }}
        >
          {columns.map((col) => (
            <span
              key={col}
              className="text-[10px] font-semibold uppercase tracking-wider"
              style={{ color: 'var(--hub-text-dim)' }}
            >
              {t(`erp.purchasing.columns.${col}`)}
            </span>
          ))}
        </div>

        <div className="divide-y" style={{ borderColor: 'var(--hub-border)' }}>
          {isLoading
            ? Array.from({ length: 6 }).map((_, i) => <SkeletonTableRow key={i} />)
            : filteredOrders.map((order) => {
                const orderId = order.id ?? '';
                return (
                  <div
                    key={order.id}
                    data-testid="purchase-order-row"
                    className="grid px-4 py-3 items-center transition-colors cursor-pointer"
                    style={{ gridTemplateColumns: '1fr 1.5fr 1fr 0.6fr 0.9fr 1fr 1.2fr' }}
                    onClick={(e) => {
                      // The number is the keyboard and screen reader route in;
                      // a click anywhere else on the row is a mouse shortcut.
                      if (!orderId || (e.target as HTMLElement).closest('a, button')) return;
                      void navigate({ to: '/erp/purchasing/$id', params: { id: orderId } });
                    }}
                    onMouseEnter={(e) => {
                      (e.currentTarget as HTMLElement).style.background = 'var(--hub-hover)';
                    }}
                    onMouseLeave={(e) => {
                      (e.currentTarget as HTMLElement).style.background = 'transparent';
                    }}
                  >
                    {orderId ? (
                      <Link
                        to="/erp/purchasing/$id"
                        params={{ id: orderId }}
                        className="text-xs font-mono font-medium hover:underline underline-offset-2 rounded focus-visible:outline focus-visible:outline-2"
                        style={{ color: 'var(--hub-text)', outlineColor: ACCENT }}
                        aria-label={t('erp.purchasing.detail.openOrder', {
                          label: purchaseOrderLabel(order),
                        })}
                      >
                        {purchaseOrderLabel(order)}
                      </Link>
                    ) : (
                      <span
                        className="text-xs font-mono font-medium"
                        style={{ color: 'var(--hub-text)' }}
                      >
                        {purchaseOrderLabel(order)}
                      </span>
                    )}
                    <span
                      className="text-sm truncate pr-2"
                      style={{ color: 'var(--hub-text-muted)' }}
                    >
                      {supplierName(order.supplierId)}
                    </span>
                    <span className="text-xs" style={{ color: 'var(--hub-text-muted)' }}>
                      {order.expectedDelivery ? formatDate(order.expectedDelivery) : ''}
                    </span>
                    <span className="text-xs font-medium" style={{ color: 'var(--hub-text)' }}>
                      <PurchaseOrderItemCount order={order} />
                    </span>
                    <span className="text-sm font-semibold" style={{ color: 'var(--hub-text)' }}>
                      {formatCurrency(order.total ?? 0, order.currency || currency)}
                    </span>
                    <span>
                      <PurchaseOrderStatusBadge status={order.status} />
                    </span>
                    <div className="flex items-center gap-1">
                      <PurchaseOrderActions order={order} />
                      <PurchaseOrderPrintAction
                        order={order}
                        supplierName={supplierName(order.supplierId)}
                        productNameById={productNameById}
                        currency={order.currency || currency}
                      />
                    </div>
                  </div>
                );
              })}
        </div>
      </motion.div>

      {showCreate && (
        <div
          className="fixed inset-0 flex items-center justify-center"
          style={{ background: 'var(--hub-overlay)', zIndex: 9999 }}
          onClick={(e) => {
            if (e.target === e.currentTarget) setShowCreate(false);
          }}
        >
          <div
            className="rounded-xl p-6 space-y-4 w-80 max-h-[90vh] overflow-y-auto"
            style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
          >
            <h3 className="text-sm font-bold" style={{ color: 'var(--hub-text)' }}>
              {t('erp.purchasing.newPurchaseOrder')}
            </h3>
            {(catalogFailed || needsSupplier || needsProduct) && (
              <div role="status" className="space-y-2 text-sm" style={{ color: 'var(--hub-text)' }}>
                {catalogFailed ? (
                  <p>{t('erp.purchasing.catalogFailed')}</p>
                ) : (
                  <>
                    {needsSupplier && (
                      <Link className="block underline" to="/erp/suppliers">
                        {t('erp.purchasing.addSupplierFirst')}
                      </Link>
                    )}
                    {needsProduct && (
                      <Link className="block underline" to="/erp/inventory">
                        {t('erp.purchasing.addProductFirst')}
                      </Link>
                    )}
                  </>
                )}
              </div>
            )}
            <select
              disabled={needsSupplier}
              value={newSupplierId}
              onChange={(e) => setNewSupplierId(e.target.value)}
              className="w-full px-3 py-2 rounded-lg text-sm outline-none"
              style={{
                background: 'var(--hub-input-bg)',
                border: '1px solid var(--hub-border)',
                color: 'var(--hub-text)',
              }}
            >
              <option value="">{t('erp.purchasing.form.selectSupplier')}</option>
              {suppliers.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </select>
            {canChooseCurrency && (
              <label
                className="flex items-center gap-3 text-sm"
                style={{ color: 'var(--hub-text)' }}
              >
                {t('erp.purchasing.form.currency')}
                <select
                  className="flex-1 px-3 py-2 rounded-lg"
                  style={{
                    background: 'var(--hub-input-bg)',
                    border: '1px solid var(--hub-border)',
                  }}
                  disabled={missingCurrency}
                  value={orderCurrency}
                  onChange={(e) => setSelectedCurrency(e.target.value)}
                >
                  <option value={baseCurrency}>
                    {baseCurrency || (loadingCurrency ? t('erpCommon.loading') : '')}
                  </option>
                  {rates.map(({ code }) => (
                    <option key={code} value={code}>
                      {code}
                    </option>
                  ))}
                </select>
              </label>
            )}
            {(missingRate || (missingCurrency && !loadingCurrency)) && (
              <p role="alert" className="text-sm" style={{ color: 'var(--erp-danger)' }}>
                {t(
                  missingRate
                    ? 'erp.purchasing.form.rateUnavailable'
                    : 'erp.purchasing.form.currencyLoadFailed'
                )}
              </p>
            )}
            <input
              value={newPoNumber}
              onChange={(e) => setNewPoNumber(e.target.value)}
              placeholder={t('erp.purchasing.form.poNumber')}
              className="w-full px-3 py-2 rounded-lg text-sm outline-none"
              style={{
                background: 'var(--hub-input-bg)',
                border: '1px solid var(--hub-border)',
                color: 'var(--hub-text)',
              }}
            />
            <input
              type="date"
              value={newExpectedDelivery}
              onChange={(e) => setNewExpectedDelivery(e.target.value)}
              className="w-full px-3 py-2 rounded-lg text-sm outline-none"
              style={{
                background: 'var(--hub-input-bg)',
                border: '1px solid var(--hub-border)',
                color: 'var(--hub-text)',
              }}
            />
            <input
              value={newNotes}
              onChange={(e) => setNewNotes(e.target.value)}
              placeholder={t('erpCommon.notesOptional')}
              className="w-full px-3 py-2 rounded-lg text-sm outline-none"
              style={{
                background: 'var(--hub-input-bg)',
                border: '1px solid var(--hub-border)',
                color: 'var(--hub-text)',
              }}
            />
            <p
              className="text-[11px] font-semibold uppercase tracking-wide"
              style={{ color: 'var(--hub-text-muted)' }}
            >
              {t('erp.purchasing.form.items')}
            </p>
            <PurchaseOrderLineFields items={newItems} onChange={setNewItems} products={products} />
            <div className="flex gap-2 justify-end">
              <button
                type="button"
                onClick={() => setShowCreate(false)}
                className="px-3 py-2 rounded-lg text-xs"
                style={{ background: 'var(--hub-hover)', color: 'var(--hub-text-muted)' }}
              >
                {t('erpCommon.cancel')}
              </button>
              <button
                type="button"
                onClick={handleCreatePO}
                disabled={
                  createMut.isPending ||
                  missingCurrency ||
                  missingRate ||
                  needsSupplier ||
                  needsProduct ||
                  !newSupplierId ||
                  !newPoNumber.trim()
                }
                className="px-3 py-2 rounded-lg text-xs font-semibold disabled:opacity-40"
                style={{ background: ACCENT, color: 'var(--erp-accent-foreground)' }}
              >
                {createMut.isPending
                  ? t('erp.common.creating')
                  : t('erp.purchasing.form.createDraft')}
              </button>
            </div>
          </div>
        </div>
      )}

      <PaginationControls
        page={page}
        hasMore={hasMore}
        itemCount={orders.length}
        onPageChange={setPage}
      />
    </motion.div>
  );
};

export default Purchasing;
