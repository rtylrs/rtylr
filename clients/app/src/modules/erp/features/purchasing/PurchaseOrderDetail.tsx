import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useMemo, useState } from 'react';
import { Link, useNavigate, useParams } from '@tanstack/react-router';
import { AlertCircle, ArrowLeft, FileQuestion } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { EmptyState } from '@voxire/ui';
import { isPurchaseOrderNotFound, usePurchaseOrderDetail } from './usePurchaseOrders';
import { purchaseOrderLabel } from './purchaseOrderStatusUtils';
import PurchaseOrderStatusBadge from './PurchaseOrderStatusBadge';
import PurchaseOrderActions from './PurchaseOrderActions';
import PurchaseOrderHistory from './PurchaseOrderHistory';
import PurchaseOrderLinesEditor from './PurchaseOrderLinesEditor';
import { canErpPermission } from '../../shared/lib/erpPermissions';
import { useSuppliers } from '../suppliers/useSuppliers';
import { useAllProducts } from '../products/useProducts';
import Breadcrumbs from '../../shared/components/Breadcrumbs';
import PrintPOButton from '../../shared/components/PrintPOButton';
import { Skeleton } from '../../shared/components/Skeleton';
import { formatCurrency, formatDate, formatDateTime, formatNumber } from '../../shared/lib/format';
import { useErpCurrency } from '../../shared/hooks/useErpCurrency';
import { pageTitle } from '../../shared/lib/pageTitle';
import { routeLabels } from '../../shared/lib/routeLabels';

const LIST_PATH = '/erp/purchasing';
const CARD: React.CSSProperties = {
  background: 'var(--hub-card)',
  border: '1px solid var(--hub-border)',
};
const LINE_COLUMNS = 'sm:grid-cols-[minmax(0,2fr)_repeat(4,minmax(0,1fr))]';

// The server writes a missing timestamp as the zero date.
function knownDate(value: string | undefined): string | undefined {
  return value && !value.startsWith('0001-') ? value : undefined;
}

const Field: React.FC<{ label: string; children: React.ReactNode }> = ({ label, children }) => (
  <div className="min-w-0">
    <dt className="text-[10px] uppercase tracking-wider" style={{ color: 'var(--hub-text-dim)' }}>
      {label}
    </dt>
    <dd className="mt-0.5 text-sm break-words" style={{ color: 'var(--hub-text)' }}>
      {children}
    </dd>
  </div>
);

const LineValue: React.FC<{ label: string; children: React.ReactNode; strong?: boolean }> = ({
  label,
  children,
  strong = false,
}) => (
  <div className="flex items-baseline justify-between gap-2 sm:block sm:text-end">
    <span className="text-[11px] sm:sr-only" style={{ color: 'var(--hub-text-dim)' }}>
      {label}
    </span>
    <span
      className={`text-sm tabular-nums ${strong ? 'font-semibold' : ''}`}
      style={{ color: 'var(--hub-text)' }}
    >
      {children}
    </span>
  </div>
);

const PurchaseOrderDetail: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { id } = useParams({ strict: false });
  const detailQuery = usePurchaseOrderDetail(id || undefined);
  const { data: supplierResult } = useSuppliers();
  const { data: products = [] } = useAllProducts();
  const currency = useErpCurrency();
  const [editing, setEditing] = useState(false);
  const productNameById = useMemo(
    () => new Map(products.map((product) => [product.id ?? '', product.name ?? ''])),
    [products]
  );
  const listTitle = t(routeLabels[LIST_PATH].title);
  const backToList = t('erp.purchasing.detail.backToList');
  const backLink = (
    <Link
      to={LIST_PATH}
      aria-label={backToList}
      title={backToList}
      className="h-9 w-9 shrink-0 pointer-coarse:h-11 pointer-coarse:w-11 rounded-lg flex items-center justify-center focus-visible:outline focus-visible:outline-2"
      style={{ background: 'var(--hub-hover)', color: 'var(--hub-text-muted)' }}
    >
      <ArrowLeft size={14} className="erp-directional-icon" aria-hidden="true" />
    </Link>
  );

  if (detailQuery.isLoading) {
    return (
      <div className="w-full min-w-0 space-y-4" role="status" aria-live="polite">
        <span className="sr-only">{t('erp.purchasing.detail.loading')}</span>
        <Skeleton className="h-8 w-56 max-w-full" />
        <Skeleton className="h-40 w-full" />
        <Skeleton className="h-56 w-full" />
      </div>
    );
  }

  const response = detailQuery.data;
  const order = response?.purchaseOrder;
  if (detailQuery.isError || !order) {
    const notFound = !detailQuery.isError || isPurchaseOrderNotFound(detailQuery.error);
    return (
      <div className="w-full min-w-0 space-y-4">
        <HelmetContainer title={pageTitle(listTitle)} />
        {backLink}
        {notFound ? (
          <EmptyState
            icon={FileQuestion}
            title={t('erp.purchasing.detail.notFound')}
            description={t('erp.purchasing.detail.notFoundDescription')}
            action={{ label: backToList, onClick: () => void navigate({ to: LIST_PATH }) }}
          />
        ) : (
          <EmptyState
            icon={AlertCircle}
            title={t('erp.purchasing.detail.loadFailed')}
            description={t('erp.purchasing.detail.loadFailedDescription')}
            action={{
              label: t('erp.purchasing.detail.retry'),
              onClick: () => void detailQuery.refetch(),
            }}
          />
        )}
      </div>
    );
  }

  const label = purchaseOrderLabel(order);
  const supplierName =
    supplierResult?.suppliers?.find((supplier) => supplier.id === order.supplierId)?.name ??
    t('erp.purchasing.supplierFallback', { id: order.supplierId ?? '' });
  const createdBy =
    response.createdByName ??
    (order.createdBy && order.createdBy !== '0'
      ? t('erp.purchasing.detail.unknownMember')
      : t('erp.purchasing.detail.notSet'));
  const items = order.items ?? [];
  const createdAt = knownDate(order.createdAt);
  const updatedAt = knownDate(order.updatedAt);
  const receivedAt = knownDate(order.receivedAt);
  const notSet = t('erp.purchasing.detail.notSet');
  const canEditLines = order.status === 'draft' && canErpPermission('erp:purchasing:create');
  // Receiving changes the order, which the server allows only with create.
  const canReceive =
    ['sent', 'approved', 'partial'].includes(order.status ?? '') &&
    canErpPermission('erp:purchasing:create');

  return (
    <div className="w-full min-w-0 space-y-4">
      <HelmetContainer title={pageTitle(t('erp.purchasing.detail.title', { label }))} />
      <Breadcrumbs items={[{ label: listTitle, to: LIST_PATH }, { label }]} />

      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 items-center gap-3">
          {backLink}
          <div className="min-w-0">
            <GuideBeside guide="erp.order" className="gap-4 pe-5 min-h-11">
              <h2
                className="text-lg sm:text-xl font-semibold font-mono break-all"
                style={{ color: 'var(--hub-text)' }}
              >
                {label}
              </h2>
            </GuideBeside>
            <div className="mt-1">
              <PurchaseOrderStatusBadge status={order.status} />
            </div>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <PurchaseOrderActions order={order} large />
          {canReceive && order.id ? (
            <GuideBeside guide="erp.order.receive" className="gap-4 pe-5 min-h-11">
              <Link
                to="/erp/receiving"
                search={{ order: order.id }}
                className="inline-flex items-center rounded-lg px-3 py-2 text-xs font-semibold focus-visible:outline focus-visible:outline-2"
                style={{
                  background: 'color-mix(in srgb, var(--erp-success) 15%, transparent)',
                  color: 'var(--erp-success)',
                }}
              >
                {t('erp.purchasing.detail.receive')}
              </Link>
            </GuideBeside>
          ) : null}
          <PrintPOButton
            order={order}
            supplierName={supplierName}
            productNameById={productNameById}
            currency={currency}
          />
        </div>
      </div>

      <section className="rounded-xl p-4 sm:p-5" style={CARD} aria-labelledby="po-detail-summary">
        <h3 id="po-detail-summary" className="sr-only">
          {t('erp.purchasing.detail.summary')}
        </h3>
        <dl className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <Field label={t('erp.purchasing.detail.supplier')}>{supplierName}</Field>
          <Field label={t('erp.purchasing.detail.location')}>
            {response.destinationLocationName ?? t('erp.purchasing.detail.noLocation')}
          </Field>
          <Field label={t('erp.purchasing.detail.createdBy')}>{createdBy}</Field>
          <Field label={t('erp.purchasing.detail.orderDate')}>
            {createdAt ? formatDate(createdAt) : notSet}
          </Field>
          <Field label={t('erp.purchasing.detail.expectedDelivery')}>
            {order.expectedDelivery ? formatDate(order.expectedDelivery) : notSet}
          </Field>
          <Field label={t('erp.purchasing.detail.receivedAt')}>
            {receivedAt ? formatDateTime(receivedAt) : notSet}
          </Field>
          <Field label={t('erp.purchasing.detail.updatedAt')}>
            {updatedAt ? formatDateTime(updatedAt) : notSet}
          </Field>
        </dl>
      </section>

      <section
        className="rounded-xl overflow-hidden"
        style={CARD}
        aria-labelledby="po-detail-lines"
      >
        <div className="flex items-center justify-between gap-3 px-4 pt-4 pb-2">
          <h3
            id="po-detail-lines"
            className="text-sm font-semibold"
            style={{ color: 'var(--hub-text)' }}
          >
            {t('erp.purchasing.detail.lines')}
          </h3>
          {canEditLines && !editing ? (
            <GuideBeside guide="erp.order.edit" className="gap-4 pe-5 min-h-11">
              <button
                type="button"
                onClick={() => setEditing(true)}
                className="rounded-lg px-3 py-1.5 text-xs font-semibold focus-visible:outline focus-visible:outline-2"
                style={{ background: 'var(--hub-hover)', color: 'var(--hub-text)' }}
              >
                {t('erp.purchasing.detail.editLines')}
              </button>
            </GuideBeside>
          ) : null}
        </div>
        {editing && canEditLines ? (
          <PurchaseOrderLinesEditor
            order={order}
            products={products}
            onClose={() => setEditing(false)}
          />
        ) : items.length === 0 ? (
          <p className="px-4 pb-4 text-sm" style={{ color: 'var(--hub-text-muted)' }}>
            {t('erp.purchasing.detail.noLines')}
          </p>
        ) : (
          <>
            <div
              aria-hidden="true"
              className={`hidden sm:grid ${LINE_COLUMNS} gap-3 px-4 py-2 text-[10px] font-semibold uppercase tracking-wider`}
              style={{ color: 'var(--hub-text-dim)', borderBottom: '1px solid var(--hub-border)' }}
            >
              <span>{t('erp.purchasing.detail.item')}</span>
              <span className="text-end">{t('erp.purchasing.detail.ordered')}</span>
              <span className="text-end">{t('erp.purchasing.detail.received')}</span>
              <span className="text-end">{t('erp.purchasing.detail.unitCost')}</span>
              <span className="text-end">{t('erp.purchasing.detail.lineTotal')}</span>
            </div>
            <ul className="divide-y" style={{ borderColor: 'var(--hub-border)' }}>
              {items.map((item, index) => {
                const quantity = item.quantityOrdered ?? 0;
                const unitCost = item.unitCost ?? 0;
                return (
                  <li
                    key={item.id ?? index}
                    data-testid="purchase-order-line"
                    className={`grid grid-cols-1 gap-1 px-4 py-3 sm:items-center sm:gap-3 ${LINE_COLUMNS}`}
                  >
                    <span
                      className="text-sm font-medium break-words"
                      style={{ color: 'var(--hub-text)' }}
                    >
                      {productNameById.get(item.productId ?? '') ||
                        t('erp.purchasing.productFallback', { id: item.productId ?? '' })}
                    </span>
                    <LineValue label={t('erp.purchasing.detail.ordered')}>
                      {formatNumber(quantity)}
                    </LineValue>
                    <LineValue label={t('erp.purchasing.detail.received')}>
                      {formatNumber(item.quantityReceived ?? 0)}
                    </LineValue>
                    <LineValue label={t('erp.purchasing.detail.unitCost')}>
                      {formatCurrency(unitCost, currency)}
                    </LineValue>
                    <LineValue label={t('erp.purchasing.detail.lineTotal')} strong>
                      {formatCurrency(item.totalCost ?? quantity * unitCost, currency)}
                    </LineValue>
                  </li>
                );
              })}
            </ul>
          </>
        )}
        <dl
          className="space-y-1 px-4 py-3 text-sm"
          style={{ borderTop: '1px solid var(--hub-border)' }}
        >
          <div className="flex justify-between gap-3">
            <dt style={{ color: 'var(--hub-text-muted)' }}>
              {t('erp.purchasing.detail.subtotal')}
            </dt>
            <dd className="tabular-nums" style={{ color: 'var(--hub-text)' }}>
              {formatCurrency(order.subtotal ?? 0, currency)}
            </dd>
          </div>
          <div className="flex justify-between gap-3">
            <dt style={{ color: 'var(--hub-text-muted)' }}>{t('erp.purchasing.detail.tax')}</dt>
            <dd className="tabular-nums" style={{ color: 'var(--hub-text)' }}>
              {formatCurrency(order.taxAmount ?? 0, currency)}
            </dd>
          </div>
          <div className="flex justify-between gap-3 font-semibold">
            <dt style={{ color: 'var(--hub-text)' }}>{t('erp.purchasing.detail.total')}</dt>
            <dd className="tabular-nums" style={{ color: 'var(--hub-text)' }}>
              {formatCurrency(order.total ?? 0, currency)}
            </dd>
          </div>
        </dl>
      </section>

      {order.notes?.trim() ? (
        <section className="rounded-xl p-4" style={CARD} aria-labelledby="po-detail-notes">
          <h3
            id="po-detail-notes"
            className="text-sm font-semibold"
            style={{ color: 'var(--hub-text)' }}
          >
            {t('erp.purchasing.detail.notes')}
          </h3>
          <p
            className="mt-1 text-sm whitespace-pre-wrap break-words"
            style={{ color: 'var(--hub-text-muted)' }}
          >
            {order.notes}
          </p>
        </section>
      ) : null}

      {order.id ? <PurchaseOrderHistory orderId={order.id} /> : null}
    </div>
  );
};

export default PurchaseOrderDetail;
