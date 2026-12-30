import { createTenantStateStorage } from '@voxire/api';

/**
 * A refund as it was sent. Until the server answers it may have moved the
 * money, so only the same refund with the same key may be sent again.
 */
export interface SentRefund {
  key: string;
  amount: number;
  /** How much of the amount goes back in cash. */
  cash: number;
  reason: string;
  note?: string;
}

const SENT = 'pos-refund-sent';

// Per business and order, not per person: whoever opens the order next, in
// another tab or after another sign-in, must find the refund that is waiting.
function storageFor(orderId: string, businessId?: string) {
  return createTenantStateStorage({ expectedBusinessId: businessId, getScopeParts: () => [orderId] });
}

function parse(text: string | null): SentRefund | null {
  if (text === null) return null;
  try {
    const { key, amount, cash, reason, note } = JSON.parse(text) as Partial<Record<keyof SentRefund, unknown>>;
    if (typeof key !== 'string' || !key || typeof reason !== 'string') return null;
    if (typeof amount !== 'number' || !(amount > 0) || typeof cash !== 'number' || !(cash >= 0 && cash <= amount)) {
      return null;
    }
    return { key, amount, cash, reason, ...(typeof note === 'string' && note ? { note } : {}) };
  } catch {
    return null;
  }
}

/** The refund of this order that was sent and not answered yet. */
export function readSentRefund(orderId: string, businessId?: string): SentRefund | null {
  return parse(storageFor(orderId, businessId).getItem(SENT));
}

/** Keeps a refund before it is sent. False when this device could not store it. */
export function keepSentRefund(orderId: string, businessId: string, refund: SentRefund): boolean {
  const storage = storageFor(orderId, businessId);
  const text = JSON.stringify(refund);
  storage.setItem(SENT, text);
  return storage.getItem(SENT) === text;
}

/** Forgets an answered refund, and only that one. */
export function forgetSentRefund(orderId: string, businessId: string, key: string): void {
  if (readSentRefund(orderId, businessId)?.key === key) storageFor(orderId, businessId).removeItem(SENT);
}
