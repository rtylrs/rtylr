import {
  BUSINESS_ID_HEADER,
  resolveTenantBusinessId,
  createOneKitClient,
  createTenantStateStorage,
  getTenantKey,
  getOneKitErrorMessage,
  readTenantItem,
  readTokenFromCookie,
  readTokenUserId,
} from '@voxire/api';
import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { GiftCardServiceClient } from '@voxire/voxie/pos/gift_card/v1/client';
import { GiftPaymentServiceClient } from '@voxire/voxie/pos/orders/payments/v2/client';
import { validateSettleGiftPaymentRequest } from '@voxire/voxie/pos/orders/payments/v2/types';
import { isRetryableTransportError } from '../../shared/utils/errorClassify';
import { pinSignInRemainingMs, useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { useCartStore, type CartItem } from '../../shared/stores/cartStore';
import { getActiveLocationScope, posLocationStorage } from '../../shared/services/storage/posTenantStorage';
import type { PaymentEntry } from '../../shared/types/pos';

export class GiftOrderUnconfirmed extends Error {}

export interface GiftScope {
  business: string;
  identity: string;
  operatorToken: string | null;
}

export function captureGiftScope(): GiftScope | null {
  const business = resolveTenantBusinessId();
  const user = readTokenUserId(readTokenFromCookie());
  const terminal = useTerminalContextStore.getState();
  const { employee, isActive, loading } = useEmployeeSessionStore.getState();
  if (
    !business ||
    !user ||
    (terminal.businessId && terminal.businessId !== business) ||
    loading ||
    isActive !== Boolean(employee) ||
    (employee &&
      (!employee.operatorToken?.trim() ||
        (pinSignInRemainingMs(employee, Date.now()) ?? 0) <= 0 ||
        !/^[1-9]\d*$/.test(employee.id) ||
        !/^[1-9]\d*$/.test(employee.posUserId) ||
        !employee.locationId ||
        employee.locationId !== terminal.locationId))
  ) {
    return null;
  }
  const identity = JSON.stringify([
    business,
    user,
    terminal.locationId,
    terminal.terminalId,
    employee?.id,
    employee?.posUserId,
  ]);
  return { business, identity, operatorToken: employee?.operatorToken ?? null };
}

export function giftScope(expected?: GiftScope): GiftScope {
  const current = captureGiftScope();
  if (
    !current ||
    (expected && (expected.identity !== current.identity || expected.operatorToken !== current.operatorToken))
  ) {
    throw new GiftOrderUnconfirmed();
  }
  return current;
}

export async function verifyGift(code: string, expected?: GiftScope) {
  const scope = giftScope(expected);
  const result = await createOneKitClient(GiftCardServiceClient, 'pos').getGiftCardByCode(
    { code },
    { headers: { [BUSINESS_ID_HEADER]: scope.business } },
  );
  giftScope(scope);
  return { card: result.giftCard, scope };
}

const PROOF = 'pos-gift-payment';

function intentStorage(orderId: string | number, expectedBusinessId?: string) {
  return createTenantStateStorage({
    expectedBusinessId,
    getScopeParts: () => [orderId],
    onUnavailable: () => {
      throw new GiftOrderUnconfirmed();
    },
  });
}

export function hasPendingGift(orderId: string | number | null | undefined): boolean {
  if (!orderId) return false;
  return readTenantItem(PROOF, { getScopeParts: () => [orderId] }) !== null;
}

// Rendering can tolerate unavailable storage. Editing a saved order cannot.
export function pendingGiftForMutation(orderId: string | number): boolean {
  return intentStorage(orderId).getItem(PROOF) !== null;
}

// A ticket opened directly in Multi Pay may have no relation to the active cart.
function linkedItems(orderId: string): readonly CartItem[] | undefined {
  const { serverOrderId, items } = useCartStore.getState();
  return serverOrderId === Number(orderId) ? items : undefined;
}

// An acknowledged order belongs only to the original cart. A different tab
// can replace the stored cart without changing the current tab's store.
export function captureGiftCart(items: readonly CartItem[], localId = useCartStore.getState().localOrderId) {
  const snapshot = JSON.stringify(items);
  return (serverId: number | null): boolean => {
    const live = useCartStore.getState();
    if (
      live.items !== items ||
      JSON.stringify(live.items) !== snapshot ||
      live.localOrderId !== localId ||
      live.serverOrderId !== serverId ||
      getActiveLocationScope() !== useTerminalContextStore.getState().locationId
    ) return false;
    try {
      const saved = posLocationStorage?.getItem('pos-active-cart');
      const cart = saved && 'state' in saved ? saved.state : null;
      return !!cart &&
        typeof cart === 'object' &&
        'localOrderId' in cart && cart.localOrderId === localId &&
        'serverOrderId' in cart && cart.serverOrderId === serverId &&
        'items' in cart && Array.isArray(cart.items) && JSON.stringify(cart.items) === snapshot;
    } catch {
      return false;
    }
  };
}

export function captureTicketCart(orderId: string) {
  const items = linkedItems(orderId);
  if (!items) return () => linkedItems(orderId) === undefined;
  const current = captureGiftCart(items);
  return () => current(Number(orderId));
}

export interface GiftDrawer {
  sessionId: number;
  orderSessionId: string;
  expectedProof: string | null;
}

// A later drawer can acknowledge an existing payment, never post against its predecessor.
export async function priorGift(
  orderId: string,
  scope: GiftScope,
  sessionId: number,
  locationId: number | null,
  required: boolean,
  load: () => Promise<Order | undefined>,
) {
  const storage = intentStorage(orderId, scope.business);
  const proof = storage.getItem(PROOF);
  if (!proof) {
    if (required || proof !== null) throw new GiftOrderUnconfirmed();
    return;
  }
  const order = await load();
  giftScope(scope);
  if (!order || order.id !== orderId || storage.getItem(PROOF) !== proof) throw new GiftOrderUnconfirmed();
  const original = order.sessionId ?? '0';
  if (original === String(sessionId) || original === '0') return { order, proof };
  if (
    !/^[1-9]\d*$/.test(original) || !Number.isSafeInteger(Number(original)) ||
    order.ownerId !== scope.business || !locationId || order.locationId !== String(locationId)
  ) throw new GiftOrderUnconfirmed();
  return {
    order,
    proof,
    replay: { sessionId: Number(original), orderSessionId: original, expectedProof: proof },
  };
}

type Line = Pick<PaymentEntry, 'method' | 'amount' | 'reference'>;

// The order is already saved. Keep only a scoped proof of the original
// tenders so re-entering the card can recover a lost reply after a restart.
export async function settleGift(
  orderId: string,
  lines: Line[],
  checkout?: { scope: GiftScope; items?: readonly CartItem[]; drawer?: GiftDrawer; replayOnly?: boolean },
  settle: (post: () => Promise<void>) => Promise<void> = post => post(),
): Promise<void> {
  const scope = giftScope(checkout?.scope);
  const storageKey = getTenantKey(PROOF, [orderId], scope.business);
  const storage = intentStorage(orderId, scope.business);
  if (!storageKey) throw new GiftOrderUnconfirmed();
  const tenders = lines.map(({ method, amount, reference }) => {
    const code = method === 'gift_card' ? reference?.trim() : undefined;
    const cents = Math.round(amount * 100);
    if (
      method === 'on_account' ||
      (method === 'gift_card' && !code) ||
      !Number.isSafeInteger(cents) ||
      cents <= 0 ||
      Math.abs(amount * 100 - cents) > 0.00001
    )
      throw new GiftOrderUnconfirmed();
    return { method, amountCents: String(cents), code };
  });
  const request = { orderId, tenders };
  if (!tenders.some((t) => t.code) || validateSettleGiftPaymentRequest(request).length) {
    throw new GiftOrderUnconfirmed();
  }
  const saved = storage.getItem(PROOF);
  const drawer = checkout?.drawer;
  if ((drawer && saved !== drawer.expectedProof) || (checkout?.replayOnly && (!drawer || !saved))) {
    throw new GiftOrderUnconfirmed();
  }
  const idempotencyKey = saved === null ? crypto.randomUUID() : saved.split(':')[0];
  // Only stable identities belong in the recovery proof. A renewed PIN can
  // resume a payment but cannot take over an in-flight confirmation.
  const items = checkout?.items ?? linkedItems(orderId);
  const currentCart = captureTicketCart(orderId);
  if (items !== linkedItems(orderId)) throw new GiftOrderUnconfirmed();
  const data = JSON.stringify([
    storageKey, scope.identity, idempotencyKey, request, items, drawer?.sessionId, drawer?.orderSessionId,
  ]);
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(data));
  const proof =
    idempotencyKey +
    ':' +
    Array.from(new Uint8Array(digest), (v) => v.toString(16).padStart(2, '0')).join('');
  if (!idempotencyKey || (saved !== null && saved !== proof)) throw new GiftOrderUnconfirmed();
  const checkAttempt = () => {
    giftScope(scope);
    if (!currentCart() || storage.getItem(PROOF) !== saved) throw new GiftOrderUnconfirmed();
  };
  checkAttempt();
  await settle(async () => {
    checkAttempt();
    if (saved === null) storage.setItem(PROOF, proof);
    if (storage.getItem(PROOF) !== proof) throw new GiftOrderUnconfirmed();
    const clear = () => {
      if (storage.getItem(PROOF) === proof) storage.removeItem(PROOF);
    };
    try {
      const reply = await createOneKitClient(GiftPaymentServiceClient, 'pos').settleGiftPayment(
        checkout?.replayOnly ? { ...request, replayOnly: true } : request,
        {
          headers: { 'Idempotency-Key': idempotencyKey, [BUSINESS_ID_HEADER]: scope.business },
        },
      );
      giftScope(scope);
      if (reply?.orderId !== orderId || storage.getItem(PROOF) !== proof) {
        throw new GiftOrderUnconfirmed();
      }
    } catch (error) {
      // Only this refusal also rules out a debit on an earlier, unanswered request.
      const closedWithoutDebit =
        error instanceof Error &&
        'statusCode' in error &&
        error.statusCode === 409 &&
        getOneKitErrorMessage(error, '') === 'gift_payment_drawer_closed';
      if (closedWithoutDebit || (saved === null && !isRetryableTransportError(error))) {
        giftScope(scope);
        clear();
      }
      throw error;
    }
    clear();
  });
}
