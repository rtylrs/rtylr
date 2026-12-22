import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { OrderServiceClient, type RequestOptions } from '@voxire/voxie/pos/orders/v1/client';
import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { useEffect, useRef } from 'react';
import { useCartStore } from '../../shared/stores/cartStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { closeIdentity } from '../close-session/closeIdentity';
import { resolveCloseSessionId } from '../close-session/closeSessionWorkflow';
import { DrawerTradeError, withDrawerTrade } from '../close-session/drawerTrade';
import { useCloseIdentity } from '../close-session/useCloseIdentity';
import { withinLimit } from '../offline-queue/sendLimit';

const client = createOneKitClient(OrderServiceClient, 'pos');
type Send<T> = (options: RequestOptions) => Promise<T>;

interface OrderTrade {
  sessionId: number;
  locationId: number | null;
  check: () => void;
  detail: (id: number, known?: Order) => Promise<Order>;
  write: <T>(send: Send<T>) => Promise<T>;
  rememberOrder: (id: number) => void;
}

const matches = (id: string | undefined, expected: number | null) =>
  id === undefined || id === '0' || (expected !== null && id === String(expected));

/** A split shares one turn through creation, line lookup and ticket mutation. */
export function useOrderTrade() {
  const origin = useCloseIdentity();
  const active = useRegisterSessionStore(state => state.activeSession);
  const mounted = useRef(false);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  const current = () => mounted.current && origin === closeIdentity() &&
    active === useRegisterSessionStore.getState().activeSession;

  const run = async <T>(operation: (trade: OrderTrade) => Promise<T>) => {
    if (!active?.scope || !current()) throw new DrawerTradeError();
    const { sessionId, locationId } = active.scope;
    let cart = useCartStore.getState();
    const verify = async () => {
      if (!current() || cart !== useCartStore.getState()) throw new DrawerTradeError();
      if (await resolveCloseSessionId(origin, locationId) !== sessionId) throw new DrawerTradeError();
      return sessionId;
    };
    return withDrawerTrade(origin, sessionId, verify, async ({ scope, assertCurrent }) => {
      const check = () => {
        assertCurrent();
        if (!current() || cart !== useCartStore.getState() ||
            (cart.branchId && cart.branchId !== locationId)) throw new DrawerTradeError();
      };
      let verified = true;
      const request = async <R>(send: Send<R>) => {
        check();
        verified = false;
        const controller = new AbortController();
        try {
          const result = await withinLimit(send({
            headers: { [BUSINESS_ID_HEADER]: scope.businessId },
            signal: controller.signal,
          }));
          assertCurrent();
          if (!current()) throw new DrawerTradeError();
          return result;
        } catch (error) {
          controller.abort();
          if (error instanceof Error && error.name === 'NoAnswerInTimeError') throw new DrawerTradeError();
          throw error;
        }
      };
      return operation({
        sessionId, locationId, check,
        async detail(id, known) {
          check();
          if (!Number.isSafeInteger(id) || id < 1) throw new DrawerTradeError();
          const order = known ?? (await request(options =>
            client.getOrderDetail({ orderId: String(id) }, options))).order;
          if (!order || order.id !== String(id) ||
              (order.ownerId !== undefined && order.ownerId !== scope.businessId) ||
              !matches(order.sessionId, sessionId) || !matches(order.locationId, locationId)) {
            throw new DrawerTradeError();
          }
          return order;
        },
        async write(send) {
          check();
          if (!verified) await withinLimit(verify()).catch(() => { throw new DrawerTradeError(); });
          return request(send);
        },
        rememberOrder(id) {
          check();
          if (!Number.isSafeInteger(id) || id < 1) throw new DrawerTradeError();
          cart.setServerOrderId(id);
          cart = useCartStore.getState();
          if (cart.serverOrderId !== id) throw new DrawerTradeError();
        },
      });
    });
  };
  return { current, run };
}
