import type { CreateRegisterEntryRequest } from '@voxire/voxie/pos/cash/v1/types';
import type { CreateOrderRequest } from '@voxire/voxie/pos/orders/v1/types';
import type { ProcessPaymentRequest } from '@voxire/voxie/pos/orders/payments/v1/types';
import type { BoundCloseSessionRequest, CloseCurrencyCount, CloseSessionRequest, CloseSessionResponse } from '@voxire/voxie/pos/session/v1/types';

/**
 * The parts of the server the offline queues talk to, kept in memory: one
 * register session, its cash, and the two refusals that make the order of
 * sending matter. Use it in place of `createOneKitClient`.
 */

export const TEST_SESSION_ID = 10;
export const TEST_STAFF_ID = '7';

/** oneKit ApiError shape: numeric statusCode plus a JSON body string. */
export function apiError(statusCode: number, message: string): Error {
  return Object.assign(new Error(`Request failed with status ${statusCode}`), {
    statusCode,
    body: JSON.stringify({ message, status_code: statusCode }),
  });
}

/** How the server's idempotency check refuses: plain JSON with the text under `error`. */
export function keyConflict(text: string): Error {
  return Object.assign(new Error('Request failed with status 409'), {
    statusCode: 409,
    body: JSON.stringify({ error: text }),
  });
}

export const STILL_PROCESSING = 'a request with this Idempotency-Key is still being processed';
const KEY_REUSED = 'this Idempotency-Key was already used with a different request';

export const droppedConnection = (): Error => new TypeError('Failed to fetch');

type Call = 'order' | 'charge' | 'entry' | 'close' | 'sessions';

interface FakeTillServer {
  open: boolean;
  openingCash: number;
  /** Every write that arrived, in order: "entry:<id>", "order", "close:10". */
  log: string[];
  entries: CreateRegisterEntryRequest[];
  closes: CloseSessionRequest[];
  /** The notes of every order created; the first one gets the id 501. */
  orders: string[];
  /** The id of every order charged. */
  paid: string[];
  /** The order each payment key paid. Only a charge that succeeded is kept. */
  paymentKeys: Map<string, string>;
  /** The server could not keep the answer of a charge, so it does not know the key again. */
  forgetsKeys: boolean;
  /** Runs before a call is answered; throw from it to make the call fail. */
  before: (call: Call, name: string) => void;
}

export const server: FakeTillServer = {
  open: true,
  openingCash: 200,
  log: [],
  entries: [],
  closes: [],
  orders: [],
  paid: [],
  paymentKeys: new Map(),
  forgetsKeys: false,
  before: () => undefined,
};

export function resetServer(): void {
  Object.assign(server, {
    open: true,
    openingCash: 200,
    log: [],
    entries: [],
    closes: [],
    orders: [],
    paid: [],
    paymentKeys: new Map(),
    forgetsKeys: false,
    before: () => undefined,
  });
}

const CASH_IN = new Set(['cash_in']);

function cashHeld(currency: string): number {
  return server.entries
    .filter((entry) => (entry.currency || 'USD') === currency)
    .reduce((sum, entry) => sum + (CASH_IN.has(entry.type ?? '') ? 1 : -1) * (entry.amount ?? 0), 0);
}

function otherCurrencies(): string[] {
  return [...new Set(server.entries.map((entry) => entry.currency || 'USD'))].filter((code) => code !== 'USD');
}

/** What the server stored for a close: the session's own currency first, then every other one. */
function storedCounts(close: CloseSessionRequest): CloseCurrencyCount[] {
  const own = { currency: 'USD', expected: server.openingCash + cashHeld('USD'), counted: close.closingFloat };
  const others = otherCurrencies().map((currency) => {
    const counted = close.counts?.find((count) => count.currency === currency)?.counted;
    return { currency, expected: cashHeld(currency), ...(counted === undefined ? {} : { counted }) };
  });
  return [own, ...others];
}

const client = {
  // The server keeps this list for 30 seconds, and drops it when a session opens or closes.
  listSessions: async () => {
    server.before('sessions', '');
    return {
      sessions: server.open
        ? [{ id: String(TEST_SESSION_ID), status: 'open', staffId: TEST_STAFF_ID, openingFloat: server.openingCash }]
        : [],
    };
  },
  getCurrentSession: async () =>
    server.open
      ? { hasOpenSession: true, session: { id: String(TEST_SESSION_ID), locationId: '4' } }
      : { hasOpenSession: false },
  getSessionCash: async () => ({
    cash: {
      currency: 'USD',
      openingFloat: server.openingCash,
      expectedCash: server.openingCash + cashHeld('USD'),
      otherCurrencies: otherCurrencies().map((currency) => ({ currency, expectedCash: cashHeld(currency) })),
    },
  }),
  createRegisterEntry: async (request: CreateRegisterEntryRequest) => {
    server.log.push(`entry:${request.clientEntryId}`);
    server.before('entry', request.clientEntryId ?? '');
    // An entry it already has is answered before the session is looked at.
    if (!server.entries.some((entry) => entry.clientEntryId === request.clientEntryId)) {
      if (!server.open) throw apiError(404, 'Session not found');
      server.entries.push(request);
    }
    return { entry: { id: String(server.entries.length) } };
  },
  boundCloseSession: async (request: BoundCloseSessionRequest): Promise<CloseSessionResponse> => {
    if (request.id !== String(TEST_SESSION_ID) || request.expectedLocationId !== '4' ||
        request.locationless || (server.open && request.mode !== 'verified_current')) {
      throw apiError(404, 'Session not found');
    }
    const replayed = !server.open;
    const { counts } = await client.closeSession(request);
    return {
      replayed, message: 'Session closed successfully',
      counts: counts.map(count => count.counted === undefined
        ? count
        : { ...count, difference: count.counted - (count.expected ?? 0) }),
    };
  },
  closeSession: async (request: CloseSessionRequest) => {
    server.log.push(`close:${request.id}`);
    server.before('close', String(request.id));
    if (!server.open) {
      const first = server.closes.find((close) => String(close.id) === String(request.id));
      if (!first) throw apiError(404, 'Session not found or already closed');
      return { counts: storedCounts(first) };
    }
    for (const count of request.counts ?? []) {
      if (!otherCurrencies().includes(count.currency ?? '')) {
        throw apiError(400, `The drawer holds no ${count.currency}`);
      }
    }
    server.open = false;
    server.closes.push(request);
    return { counts: storedCounts(request) };
  },
  createOrder: async (request: CreateOrderRequest) => {
    server.log.push('order');
    server.before('order', request.notes ?? '');
    server.orders.push(request.notes ?? '');
    return { orderId: String(500 + server.orders.length) };
  },
  processPayment: async (request: ProcessPaymentRequest, options?: { headers?: Record<string, string> }) => {
    server.log.push('charge');
    server.before('charge', String(request.orderId));
    const orderId = String(request.orderId);
    const key = options?.headers?.['Idempotency-Key'] ?? '';
    const paidBefore = server.paymentKeys.get(key);
    if (paidBefore === orderId) return {};
    if (paidBefore) throw keyConflict(KEY_REUSED);
    if (server.paid.includes(orderId)) throw apiError(409, 'Order is already paid');
    server.paid.push(orderId);
    if (!server.forgetsKeys) server.paymentKeys.set(key, orderId);
    return {};
  },
};

export const fakeTillClient = (): typeof client => client;
