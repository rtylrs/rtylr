import type { CreateRegisterEntryRequest } from '@voxire/voxie/pos/cash/v1/types';
import type { CreateOrderRequest } from '@voxire/voxie/pos/orders/v1/types';
import type { ProcessPaymentRequest } from '@voxire/voxie/pos/orders/payments/v1/types';
import type { CloseSessionRequest } from '@voxire/voxie/pos/session/v1/types';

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

const client = {
  listSessions: async () => {
    server.before('sessions', '');
    return {
      sessions: server.open
        ? [{ id: String(TEST_SESSION_ID), status: 'open', staffId: TEST_STAFF_ID, openingFloat: server.openingCash }]
        : server.closes.map((close) => ({
            id: String(close.id),
            status: 'closed',
            staffId: TEST_STAFF_ID,
            closingFloat: close.closingFloat,
          })),
    };
  },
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
    if (!server.open) throw apiError(400, 'The register session is not open');
    if (!server.entries.some((entry) => entry.clientEntryId === request.clientEntryId)) {
      server.entries.push(request);
    }
    return { entry: { id: String(server.entries.length) } };
  },
  closeSession: async (request: CloseSessionRequest) => {
    server.log.push(`close:${request.id}`);
    server.before('close', String(request.id));
    if (!server.open) throw apiError(404, 'Session not found or already closed');
    for (const count of request.counts ?? []) {
      if (!otherCurrencies().includes(count.currency ?? '')) {
        throw apiError(400, `The drawer holds no ${count.currency}`);
      }
    }
    server.open = false;
    server.closes.push(request);
    return {};
  },
  createOrder: async (request: CreateOrderRequest) => {
    server.log.push('order');
    server.before('order', request.notes ?? '');
    server.orders.push(request.notes ?? '');
    return { orderId: String(500 + server.orders.length) };
  },
  processPayment: async (request: ProcessPaymentRequest) => {
    server.log.push('charge');
    server.before('charge', String(request.orderId));
    server.paid.push(String(request.orderId));
    return {};
  },
};

export const fakeTillClient = (): typeof client => client;
