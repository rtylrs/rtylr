import {
  BUSINESS_ID_HEADER,
  resolveTenantBusinessId,
  createOneKitClient,
  getTenantKey,
  readTenantItem,
  readTokenFromCookie,
  readTokenUserId,
} from '@voxire/api';
import { GiftCardServiceClient } from '@voxire/voxie/pos/gift_card/v1/client';
import { GiftPaymentServiceClient } from '@voxire/voxie/pos/orders/payments/v2/client';
import { validateSettleGiftPaymentRequest } from '@voxire/voxie/pos/orders/payments/v2/types';
import { isRetryableTransportError } from '../../shared/utils/errorClassify';
import { pinSignInRemainingMs, useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import type { CartItem } from '../../shared/stores/cartStore';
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

function intentKey(orderId: string): string | null {
  return getTenantKey('pos-gift-payment', [orderId]);
}

export function hasPendingGift(orderId: string | number | null | undefined): boolean {
  if (!orderId) return false;
  return readTenantItem('pos-gift-payment', { getScopeParts: () => [orderId] }) !== null;
}

// Rendering may tolerate unavailable storage. Mutating a saved order requires
// proof that an unresolved gift payment will not be overwritten.
export function pendingGiftForMutation(orderId: string | number): boolean {
  const key = intentKey(String(orderId));
  if (!key) throw new GiftOrderUnconfirmed();
  try {
    return localStorage.getItem(key) !== null;
  } catch {
    throw new GiftOrderUnconfirmed();
  }
}

type Line = Pick<PaymentEntry, 'method' | 'amount' | 'reference'>;

// The order is already saved. Keep only a scoped proof of the original
// tenders so re-entering the card can recover a lost reply after a restart.
export async function settleGift(
  orderId: string,
  lines: Line[],
  checkout?: { scope: GiftScope; items?: readonly CartItem[] },
): Promise<void> {
  const scope = giftScope(checkout?.scope);
  const storageKey = intentKey(orderId);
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
  const saved = localStorage.getItem(storageKey);
  const idempotencyKey = saved === null ? crypto.randomUUID() : saved.split(':')[0];
  // Only stable identities belong in the recovery proof. A renewed PIN can
  // resume a payment but cannot take over an in-flight confirmation.
  const data = JSON.stringify([storageKey, scope.identity, idempotencyKey, request, checkout?.items]);
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(data));
  const proof =
    idempotencyKey +
    ':' +
    Array.from(new Uint8Array(digest), (v) => v.toString(16).padStart(2, '0')).join('');
  giftScope(scope);
  if (
    !idempotencyKey ||
    (saved !== null && saved !== proof) ||
    intentKey(orderId) !== storageKey ||
    localStorage.getItem(storageKey) !== saved
  ) {
    throw new GiftOrderUnconfirmed();
  }
  if (saved === null) localStorage.setItem(storageKey, proof);
  if (localStorage.getItem(storageKey) !== proof) throw new GiftOrderUnconfirmed();
  const clear = () => {
    if (localStorage.getItem(storageKey) === proof) localStorage.removeItem(storageKey);
  };
  try {
    const reply = await createOneKitClient(GiftPaymentServiceClient, 'pos').settleGiftPayment(
      request,
      {
        headers: { 'Idempotency-Key': idempotencyKey, [BUSINESS_ID_HEADER]: scope.business },
      },
    );
    giftScope(scope);
    if (reply?.orderId !== orderId || localStorage.getItem(storageKey) !== proof) {
      throw new GiftOrderUnconfirmed();
    }
  } catch (error) {
    if (saved === null && !isRetryableTransportError(error)) {
      giftScope(scope);
      clear();
    }
    throw error;
  }
  clear();
}
