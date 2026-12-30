import { BUSINESS_ID_HEADER, createOneKitClient, readTenantItem } from '@voxire/api';
import { OrderServiceClient, type RequestOptions } from '@voxire/voxie/pos/orders/v1/client';
import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { useLayoutEffect, useRef } from 'react';
import { getActiveLocationScope } from '../../shared/services/storage/posTenantStorage';
import { useCartStore } from '../../shared/stores/cartStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { closeIdentity, trustedSessionId } from '../close-session/closeIdentity';
import { markDrawerMovement } from '../close-session/drawerMovement';
import { resolveCloseSessionId, resolveOpenSessionId } from '../close-session/closeSessionWorkflow';
import { DrawerTradeError, UnansweredRequestError, withDrawerTrade } from '../close-session/drawerTrade';
import { useCloseIdentity } from '../close-session/useCloseIdentity';
import { withinLimit } from '../offline-queue/sendLimit';
import { isPaidOrder } from './paidCart';

const client = createOneKitClient(OrderServiceClient, 'pos');
type Send<T> = (options: RequestOptions) => Promise<T>;

interface OrderTrade {
  sessionId: number;
  businessId: string;
  settle: <T>(send: () => Promise<T>, mode?: 'offline') => Promise<T>;
  locationId: number | null;
  /** The server took a payment. settle calls it, only a payment sent without settle has to. */
  paymentTaken: () => void;
  check: () => void;
  detail: (id: number, known?: Order) => Promise<Order>;
  /** As detail, but a paid order may also be from an earlier drawer. */
  saved: (id: number, known?: Order) => Promise<Order>;
  write: <T>(send: Send<T>) => Promise<T>;
  rememberOrder: (id: number) => void;
}

const matches = (id: string | undefined, expected: number | null) =>
  id === undefined || id === '0' || (expected !== null && id === String(expected));

function cartSnapshot(businessId: string, locationId: number | null, cart: ReturnType<typeof useCartStore.getState>) {
  if (getActiveLocationScope() !== locationId) throw new DrawerTradeError();
  if (!locationId) return null;
  try {
    const raw = readTenantItem('pos-active-cart', {
      expectedBusinessId: businessId,
      getScopeParts: () => [locationId],
      onUnavailable: () => { throw new DrawerTradeError(); },
    });
    if (raw === null) throw new DrawerTradeError();
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object' || !('state' in parsed)) throw new DrawerTradeError();
    const saved = parsed.state;
    const checkout = useCartStore.persist.getOptions().partialize?.(cart);
    if (checkout && saved && typeof saved === 'object' && 'items' in saved &&
        'localOrderId' in saved && 'serverOrderId' in saved &&
        Object.entries(checkout).every(([field, value]) =>
          JSON.stringify(Reflect.get(saved, field)) === JSON.stringify(value))) return raw;
  } catch {
    // Unreadable or malformed storage cannot prove this cart is still current.
  }
  throw new DrawerTradeError();
}

/** What was paid for. A screen the cashier goes to may still change the rest, such as the table. */
function saleOf(cart: ReturnType<typeof useCartStore.getState>): string {
  return JSON.stringify([
    cart.serverOrderId, cart.localOrderId, cart.items, cart.orderDiscount, cart.tipAmount,
  ]);
}

/** A persisted ticket or refund is independent of the till's live cart. */
export function useOrderTrade(mode: 'cart' | 'checkout' | 'ticket' | 'refund' = 'cart', ticketId?: string) {
  const origin = useCloseIdentity();
  const linked = () => mode === 'checkout' || (mode === 'ticket' && ticketId != null &&
    useCartStore.getState().serverOrderId === Number(ticketId));
  const renderedCart = linked() ? useCartStore.getState() : null;
  const active = useRegisterSessionStore(state => state.activeSession);
  const mounted = useRef(false);
  const route = useRef(ticketId);
  route.current = ticketId;
  // Set while React puts the screen up, not after: a tap that lands as soon as
  // the button shows must not be refused as a stale screen.
  useLayoutEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  const shown = () => mounted.current && route.current === ticketId;
  const sameDrawer = () => origin === closeIdentity() &&
    active === useRegisterSessionStore.getState().activeSession;
  const current = () => shown() && sameDrawer();
  /** The same person and drawer, but this screen is no longer open. */
  const left = () => !shown() && sameDrawer();

  const run = async <T>(operation: (trade: OrderTrade) => Promise<T>, allowOffline = false) => {
    if (!active?.scope || !current()) throw new DrawerTradeError();
    const { sessionId, locationId, businessId } = active.scope;
    let cart = renderedCart ?? useCartStore.getState();
    const readCart = () => renderedCart ? cartSnapshot(businessId, locationId, cart) : null;
    let snapshot = readCart();
    let posted = false;
    // The one place that knows the server took a payment, also when the cashier
    // has left the screen. From here on the sale is finished without the screen:
    // a paid cart must not stay open. A refund still needs its screen.
    const paymentTaken = () => {
      posted = mode === 'checkout' || mode === 'ticket';
    };
    const checkOwner = () => {
      if (!(posted ? sameDrawer() : current()) || linked() !== !!renderedCart || (renderedCart && trustedSessionId() !== sessionId)) {
        throw new DrawerTradeError();
      }
      const now = useCartStore.getState();
      if (posted && renderedCart && now !== cart && saleOf(now) === saleOf(cart)) {
        cart = now;
        snapshot = readCart();
      }
      if ((mode === 'cart' || renderedCart) && (cart !== useCartStore.getState() ||
          (cart.branchId && cart.branchId !== locationId) || readCart() !== snapshot)) throw new DrawerTradeError();
    };
    const verify = async (offline = false) => {
      checkOwner();
      const id = offline ? await resolveOpenSessionId() : await resolveCloseSessionId(origin, locationId);
      if (id !== sessionId) throw new DrawerTradeError();
      return sessionId;
    };
    return withDrawerTrade(origin, sessionId, () => verify(allowOffline), async ({ scope, assertCurrent }) => {
      const check = () => {
        assertCurrent();
        checkOwner();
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
          // Retain a confirmed checkout ID even if a close now prevents the charge.
          if (mode === 'checkout') checkOwner();
          else check();
          return result;
        } catch (error) {
          controller.abort();
          if (error instanceof Error && error.name === 'NoAnswerInTimeError') throw new UnansweredRequestError();
          throw error;
        }
      };
      const readOrder = async (id: number, known?: Order): Promise<Order> => {
        check();
        if (!Number.isSafeInteger(id) || id < 1) throw new DrawerTradeError();
        const order = known ?? (await request(options =>
          client.getOrderDetail({ orderId: String(id) }, options))).order;
        if (!order || order.id !== String(id) ||
            (order.ownerId !== undefined && order.ownerId !== scope.businessId) ||
            !matches(order.locationId, locationId)) {
          throw new DrawerTradeError();
        }
        return order;
      };
      return operation({
        paymentTaken,
        sessionId, locationId, businessId, check,
        async settle(send, kind) {
          check();
          if (!verified) await withinLimit(verify(kind === 'offline')).catch(() => { throw new DrawerTradeError(); });
          check();
          if (!markDrawerMovement(businessId, sessionId)) throw new DrawerTradeError();
          check();
          // A local timeout cannot cancel a money POST or release the drawer for closing.
          const result = await send();
          // A sale that is stored on this till is finished here, whatever becomes
          // of the register now. The server has not seen it.
          if (kind === 'offline') return result;
          paymentTaken();
          check();
          return result;
        },
        async detail(id, known) {
          const order = await readOrder(id, known);
          if (!matches(order.sessionId, sessionId)) throw new DrawerTradeError();
          return order;
        },
        async saved(id, known) {
          const order = await readOrder(id, known);
          if (!isPaidOrder(order) && !matches(order.sessionId, sessionId)) throw new DrawerTradeError();
          return order;
        },
        async write(send) {
          check();
          if (!verified) await withinLimit(verify()).catch(() => { throw new DrawerTradeError(); });
          return request(send);
        },
        rememberOrder(id) {
          if (mode === 'checkout') checkOwner();
          else check();
          if (!Number.isSafeInteger(id) || id < 1) throw new DrawerTradeError();
          cart.setServerOrderId(id);
          cart = useCartStore.getState();
          if (cart.serverOrderId !== id) throw new DrawerTradeError();
          snapshot = readCart();
        },
      });
    });
  };
  const unchangedCart = () => {
    const cart = useCartStore.getState();
    return () => {
      if (!active?.scope || !current() || cart !== useCartStore.getState()) return false;
      try {
        cartSnapshot(active.scope.businessId, active.scope.locationId, cart);
        return true;
      } catch {
        return false;
      }
    };
  };
  return { current, left, run, unchangedCart };
}
