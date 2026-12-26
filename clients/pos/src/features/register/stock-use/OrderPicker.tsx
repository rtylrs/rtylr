import React, { useId } from 'react';
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { createOneKitClient } from '@voxire/api';
import { OrderServiceClient } from '@voxire/voxie/pos/orders/v1/client';
import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { usePosQueryScope } from '../../../shared/hooks/usePosQueryScope';
import { useOfflineQueueStore } from '../../../shared/stores/offlineQueueStore';

const orderClient = createOneKitClient(OrderServiceClient, 'pos');
const PAGE_SIZE = 100;
/** The list holds every location's orders, so it is read on until this location has enough. */
const ENOUGH = 20;
const MOST_PAGES = 3;

async function latestOrdersOf(locationId: string): Promise<Order[]> {
  const found = new Map<string, Order>();
  for (let page = 1; page <= MOST_PAGES; page += 1) {
    const answer = await orderClient.listOrders({
      status: '',
      dateFrom: '',
      dateTo: '',
      search: '',
      page,
      pageSize: PAGE_SIZE,
    });
    // An order made meanwhile moves the others along, so one can come twice.
    for (const order of answer.orders ?? []) {
      if (order.id && order.orderNumber && order.locationId === locationId) found.set(order.id, order);
    }
    if (!answer.hasMore || found.size >= ENOUGH) break;
  }
  return [...found.values()];
}

interface OrderPickerProps {
  value: string;
  onChange: (orderId: string) => void;
  disabled?: boolean;
}

/**
 * The location's latest orders. An order still waiting on this till has no
 * number the server knows, so it is not offered; the note can name it.
 */
const OrderPicker: React.FC<OrderPickerProps> = ({ value, onChange, disabled = false }) => {
  const { t } = useTranslation();
  const { businessId, locationId } = usePosQueryScope();
  const online = useOfflineQueueStore((s) => s.online);
  const id = useId();
  const recent = useQuery({
    queryKey: ['pos-stock-use-orders', businessId, locationId],
    queryFn: () => latestOrdersOf(String(locationId)),
    enabled: Boolean(online && businessId && locationId),
    staleTime: 30 * 1000,
    retry: 1,
  });
  const orders = recent.data ?? [];

  if (orders.length === 0) {
    return recent.isFetching ? null : (
      <p className="text-xs text-pos-muted">{t('register.stock.noOrders')}</p>
    );
  }
  return (
    <div className="space-y-1.5">
      <label htmlFor={id} className="block text-xs text-pos-muted uppercase">
        {t('register.stock.order')}
      </label>
      <select
        id={id}
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value)}
        className="w-full h-12 px-3 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none focus:border-pos-text"
      >
        <option value="">{t('register.stock.noOrder')}</option>
        {orders.map((order) => (
          <option key={order.id} value={order.id}>
            {order.customerName ? `${order.orderNumber} · ${order.customerName}` : order.orderNumber}
          </option>
        ))}
      </select>
    </div>
  );
};

export default OrderPicker;
