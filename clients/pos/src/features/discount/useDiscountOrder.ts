import { useCallback, useEffect, useState } from 'react';
import { createOneKitClient } from '@voxire/api';
import type { DiscountOrderRequest } from '@voxire/voxie/pos/orders/discounts/v1/types';
import { OrderDiscountServiceClient } from '@voxire/voxie/pos/orders/discounts/v1/client';
import { OrderServiceClient } from '@voxire/voxie/pos/orders/v1/client';
import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { useCartStore } from '../../shared/stores/cartStore';
import { useOrderDiscountStore } from '../../shared/stores/orderDiscountStore';
import { isRetryableTransportError } from '../../shared/utils/errorClassify';
import { withinLimit } from '../offline-queue/sendLimit';
import { sameTotal } from '../orders/orderTotal';

const discountClient = createOneKitClient(OrderDiscountServiceClient, 'pos');
const orderClient = createOneKitClient(OrderServiceClient, 'pos');

/** Reads the order, and gives its discount to the cart when it is the cart's own. */
async function readOrder(orderId: string): Promise<Order> {
  const { order } = await withinLimit(orderClient.getOrderDetail({ orderId }));
  if (order?.id !== orderId) throw new Error('Another order was read');
  const { serverOrderId, orderDiscount, setOrderDiscount } = useCartStore.getState();
  const discount = order.discountAmount ?? 0;
  if (serverOrderId === Number(orderId) && !sameTotal(orderDiscount?.value ?? 0, discount)) {
    setOrderDiscount(discount > 0 ? { type: 'fixed', value: discount } : null);
  }
  return order;
}

/**
 * The order a discount is given on. It is read before, so that nobody gives a
 * second discount without seeing the first, and again after.
 */
export function useDiscountOrder(orderId: string | undefined) {
  const id = /^[1-9]\d*$/.test(orderId ?? '') ? orderId : undefined;
  const [order, setOrder] = useState<Order | null>(null);
  const [failed, setFailed] = useState(false);
  const ownTotal = useCartStore((s) =>
    id !== undefined && s.serverOrderId === Number(id) ? s.total() - s.tipAmount : null
  );

  const read = useCallback(async () => {
    if (!id) return;
    setOrder(null);
    setFailed(false);
    try {
      setOrder(await readOrder(id));
    } catch {
      setFailed(true);
    }
  }, [id]);
  useEffect(() => {
    void read();
  }, [read]);

  /** False when the discount is saved but the new total could not be read. */
  const send = async (request: DiscountOrderRequest): Promise<boolean> => {
    const before = order?.discountAmount ?? 0;
    useOrderDiscountStore.setState({ sending: true });
    try {
      let unanswered: unknown;
      try {
        await withinLimit(discountClient.discountOrder(request));
      } catch (error) {
        // Refused, so nothing changed. Without an answer it may be saved.
        if (!isRetryableTransportError(error)) throw error;
        unanswered = error;
      }
      let after: Order;
      try {
        after = await readOrder(request.orderId ?? '');
      } catch {
        if (!unanswered) return false;
        setOrder(null);
        setFailed(true);
        throw unanswered;
      }
      setOrder(after);
      if (unanswered && !((after.discountAmount ?? 0) > before)) throw unanswered;
      return true;
    } finally {
      useOrderDiscountStore.setState({ sending: false });
    }
  };

  return {
    /** The discount so far and the total it leaves, once they are read. */
    known: order && {
      discount: order.discountAmount ?? 0,
      // The cart may hold changes that are not saved yet.
      total: ownTotal ?? order.total ?? 0,
    },
    failed,
    /** An order that was never saved has nothing to read, and gets no discount. */
    unsaved: id === undefined,
    read,
    send,
  };
}
