import React, { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { createOneKitClient } from '@voxire/api';
import { PurchaseOrderServiceClient } from '@voxire/voxie/pos/purchase_order/v1/client';
import type { RegisterPurchaseOrder } from '@voxire/voxie/pos/purchase_order/v1/types';
import { operatorTokenHeader } from '../../../shared/services/api/operatorToken';
import { isRetryableTransportError } from '../../../shared/utils/errorClassify';

interface PurchaseOrderPickProps {
  supplierId: string;
  locationId: number;
  onPick: (order: RegisterPurchaseOrder) => void;
  onCancel: () => void;
}

/** The most orders the server returns in one page; a supplier rarely has more open. */
const PAGE_SIZE = 20;

const orderClient = createOneKitClient(PurchaseOrderServiceClient, 'pos');

type Load =
  | { state: 'loading' }
  | { state: 'offline' }
  | { state: 'failed' }
  | { state: 'ready'; orders: RegisterPurchaseOrder[] };

/**
 * Lists the supplier's open purchase orders for this location. The list is
 * read when it opens, so it needs a connection; offline the cashier is told
 * so and can still add products by hand.
 */
const PurchaseOrderPick: React.FC<PurchaseOrderPickProps> = ({ supplierId, locationId, onPick, onCancel }) => {
  const { t } = useTranslation();
  const [load, setLoad] = useState<Load>({ state: 'loading' });
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let live = true;
    if (typeof navigator !== 'undefined' && navigator.onLine === false) {
      setLoad({ state: 'offline' });
      return;
    }
    setLoad({ state: 'loading' });
    orderClient
      .listRegisterOpenPurchaseOrders(
        { locationId: String(locationId), supplierId, page: 1, pageSize: PAGE_SIZE },
        { headers: operatorTokenHeader() }
      )
      .then((response) => {
        if (live) setLoad({ state: 'ready', orders: response.purchaseOrders ?? [] });
      })
      .catch((error: unknown) => {
        if (live) setLoad({ state: isRetryableTransportError(error) ? 'offline' : 'failed' });
      });
    return () => {
      live = false;
    };
  }, [supplierId, locationId, attempt]);

  return (
    <div className="space-y-2 rounded-lg border border-pos-border bg-white/5 p-3">
      <div className="flex items-center justify-between gap-3">
        <p className="text-sm font-semibold text-pos-text">{t('register.goods.orders.title')}</p>
        <button
          type="button"
          onClick={onCancel}
          className="h-11 shrink-0 rounded-lg bg-white/8 px-3 text-sm font-semibold text-pos-text"
        >
          {t('register.goods.orders.cancel')}
        </button>
      </div>
      {load.state === 'loading' && (
        <p className="text-sm text-pos-muted" role="status">
          {t('register.goods.orders.loading')}
        </p>
      )}
      {(load.state === 'offline' || load.state === 'failed') && (
        <div className="space-y-2" role="alert">
          <p className="text-sm text-pos-muted">
            {t(load.state === 'offline' ? 'register.goods.orders.offline' : 'register.goods.orders.failed')}
          </p>
          <button
            type="button"
            onClick={() => setAttempt((n) => n + 1)}
            className="h-11 rounded-lg bg-white/8 px-3 text-sm font-semibold text-pos-text"
          >
            {t('register.goods.orders.retry')}
          </button>
        </div>
      )}
      {load.state === 'ready' && load.orders.length === 0 && (
        <p className="text-sm text-pos-muted">{t('register.goods.orders.none')}</p>
      )}
      {load.state === 'ready' && load.orders.length > 0 && (
        <ul className="space-y-1.5">
          {load.orders.map((order) => (
            <li key={order.id}>
              <button
                type="button"
                onClick={() => onPick(order)}
                className="flex min-h-11 w-full items-center justify-between gap-3 rounded-lg border border-pos-border bg-pos-card px-3 py-2 text-start text-pos-text hover:border-white/25"
              >
                <span className="min-w-0 truncate font-semibold" dir="auto">
                  {order.poNumber || order.id}
                </span>
                <span className="shrink-0 text-xs text-pos-muted">
                  {order.expectedDelivery
                    ? t('register.goods.orders.expected', { date: order.expectedDelivery })
                    : t('register.goods.orders.lines', { count: order.items?.length ?? 0 })}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
};

export default PurchaseOrderPick;
