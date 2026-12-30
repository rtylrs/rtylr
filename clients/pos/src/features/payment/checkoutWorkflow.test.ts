import { clearTestBusinessToken, setTestBusinessToken } from "../../test/tokenHelper";
import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import {
  buildCashTender,
  buildCheckoutOrder,
  buildCreateOrderPayload,
  buildOfflineTender,
  processCheckout,
  type ChargeOrderRequest,
} from "./checkoutWorkflow";
import { useOfflineQueueStore } from "../../shared/stores/offlineQueueStore";
import type { CartItem } from "../../shared/stores/cartStore";

const items: CartItem[] = [
  {
    lineId: "1::",
    id: "1::",
    productId: 1,
    name: "Burger",
    unitPrice: 10,
    price: 10,
    quantity: 2,
    modifiers: [],
    discountPct: 0,
    discountAmount: 0,
    taxRate: 0,
    status: "pending",
  },
];

const basePayload = buildCreateOrderPayload({ items, method: "cash" });

afterEach(clearTestBusinessToken);

beforeEach(() => {
  setTestBusinessToken(88);
  useOfflineQueueStore.setState({ queue: [], online: true });
});

const onlineOrder = (id = "local-1") =>
  buildCheckoutOrder({
    id,
    items,
    subtotal: 20,
    tax: 1.6,
    total: 21.6,
    customerId: 7,
    createdAt: "2026-05-06T00:00:00.000Z",
  });

describe("buildCheckoutOrder", () => {
  it("builds a paid local order from the cart snapshot", () => {
    const order = buildCheckoutOrder({
      id: "local-1",
      items,
      subtotal: 20,
      tax: 1.6,
      total: 21.6,
      customerId: 7,
      createdAt: "2026-05-06T00:00:00.000Z",
    });

    expect(order).toMatchObject({
      id: "local-1",
      status: "paid",
      subtotal: 20,
      tax: 1.6,
      total: 21.6,
      customerId: "7",
    });
    expect(order.items).toEqual([
      { id: "1::", name: "Burger", price: 10, quantity: 2, notes: "" },
    ]);
  });

  it.each([
    ["$1.50 at 11%", 1.5 + 1.5 * 0.11, 1.67],
    ["$4.50 at 11%", 4.5 + 4.5 * 0.11, 5],
    ["3 at $2.71 without tax", 2.71 * 3, 8.13],
    ["3 at 5000 lira at 11%", 15000 + 15000 * 0.11, 16650],
  ])("takes the total in cents, as the server stores it: %s", (_sale, total, cents) => {
    expect(
      buildCheckoutOrder({ id: "local-1", items, subtotal: 0, tax: 0, total, createdAt: "2026-05-06T00:00:00.000Z" }).total,
    ).toBe(cents);
  });
});

describe("processCheckout", () => {
  // The real api client camelCases responses, so the backend's order_id arrives
  // as orderId. This asserts the runtime contract (regression guard for the
  // checkout that threw because it only read id/order_id).
  it("reads the camelCased orderId the api client actually returns", async () => {
    const createOrder = vi.fn(() =>
      Promise.resolve({ orderId: "555", orderNumber: "ORD-555" }),
    );
    const chargeOrder = vi.fn(() => Promise.resolve());

    const result = await processCheckout({
      order: buildCheckoutOrder({
        id: "local-1",
        items,
        subtotal: 20,
        tax: 1.6,
        total: 21.6,
        customerId: 7,
        createdAt: "2026-05-06T00:00:00.000Z",
      }),
      payload: basePayload,
      method: "card",
      createOrder,
      chargeOrder,
      enqueueOffline: vi.fn(),
      recordCashSale: vi.fn(),
    });

    expect(result).toEqual({
      status: "online",
      orderId: 555,
      orderNumber: "ORD-555",
    });
    expect(chargeOrder).toHaveBeenCalledWith({
      orderId: "555",
      paymentMethod: "card",
      amountPaid: 21.6,
      idempotencyKey: expect.any(String),
    });
  });

  it("persists a resumed cart before charging the existing order", async () => {
    const persistExistingOrder = vi.fn(async () => 21.6);
    const chargeOrder = vi.fn(() => Promise.resolve());

    const result = await processCheckout({
      order: buildCheckoutOrder({
        id: "local-1",
        items,
        subtotal: 20,
        tax: 1.6,
        total: 21.6,
        customerId: 7,
        createdAt: "2026-05-06T00:00:00.000Z",
      }),
      payload: basePayload,
      method: "card",
      existingOrderId: 55,
      persistExistingOrder,
      createOrder: vi.fn(),
      chargeOrder,
      enqueueOffline: vi.fn(),
      recordCashSale: vi.fn(),
    });

    expect(result).toEqual({ status: "online", orderId: 55 });
    expect(persistExistingOrder.mock.invocationCallOrder[0]).toBeLessThan(
      chargeOrder.mock.invocationCallOrder[0],
    );
    expect(chargeOrder).toHaveBeenCalledWith({
      orderId: "55",
      paymentMethod: "card",
      amountPaid: 21.6,
      idempotencyKey: expect.any(String),
    });
  });

  it("creates and charges the order online", async () => {
    const createOrder = vi.fn(() => Promise.resolve({ orderId: "123" }));
    const chargeOrder = vi.fn(() => Promise.resolve());
    const enqueueOffline = vi.fn();
    const recordCashSale = vi.fn();

    const result = await processCheckout({
      order: buildCheckoutOrder({
        id: "local-1",
        items,
        subtotal: 20,
        tax: 1.6,
        total: 21.6,
        customerId: 7,
        createdAt: "2026-05-06T00:00:00.000Z",
      }),
      payload: basePayload,
      method: "cash",
      createOrder,
      chargeOrder,
      enqueueOffline,
      recordCashSale,
    });

    expect(result).toEqual({ status: "online", orderId: 123 });
    expect(chargeOrder).toHaveBeenCalledWith({
      orderId: "123",
      paymentMethod: "cash",
      amountPaid: 21.6,
      idempotencyKey: expect.any(String),
    });
    expect(enqueueOffline).not.toHaveBeenCalled();
    expect(recordCashSale).toHaveBeenCalledWith(21.6, "local-1");
  });

  it("builds the tender a queued cash sale must be charged on reconnect", async () => {
    const order = onlineOrder();
    const recordCashSale = vi.fn();

    await processCheckout({
      order,
      payload: basePayload,
      method: "cash",
      createOrder: vi.fn(() => Promise.reject(new Error("Network Error"))),
      chargeOrder: vi.fn(),
      // The same call features/payment/index.tsx makes.
      enqueueOffline: (payload) => {
        useOfflineQueueStore
          .getState()
          .enqueue(payload, { tender: buildOfflineTender("cash", order) });
      },
      recordCashSale,
    });

    // One entry, one write: the tender and the key land together, so the drain
    // can never find a queued sale it cannot charge.
    const [entry] = useOfflineQueueStore.getState().queue;
    const tender = entry.tender;
    expect(tender).toBeDefined();
    expect(tender?.paymentMethod).toBe("cash");
    // Same amount the drawer was credited with: a different figure here would
    // settle the sale for a number the customer never handed over.
    expect(tender?.amountPaid).toBe(recordCashSale.mock.calls[0][0]);
    expect(tender?.localOrderId).toBe("local-1");
    expect(entry.idempotencyKey).toEqual(expect.any(String));
  });

  it("queues a cash order when order creation fails before reaching the server", async () => {
    const order = onlineOrder();
    const enqueueOffline = vi.fn();
    const recordCashSale = vi.fn();

    const result = await processCheckout({
      order,
      payload: basePayload,
      method: "cash",
      createOrder: vi.fn(() => Promise.reject(new Error("Network Error"))),
      chargeOrder: vi.fn(),
      enqueueOffline,
      recordCashSale,
    });

    expect(result).toEqual({ status: "queued" });
    expect(enqueueOffline).toHaveBeenCalledWith(basePayload);
    expect(recordCashSale).toHaveBeenCalledWith(21.6, "local-1");
  });

  it("queues an on account sale offline without crediting the drawer", async () => {
    const order = onlineOrder();
    const enqueueOffline = vi.fn();
    const recordCashSale = vi.fn();

    const result = await processCheckout({
      order,
      payload: basePayload,
      method: "on_account",
      createOrder: vi.fn(() => Promise.reject(new Error("Network Error"))),
      chargeOrder: vi.fn(),
      enqueueOffline,
      recordCashSale,
    });

    expect(result).toEqual({ status: "queued" });
    expect(enqueueOffline).toHaveBeenCalledWith(basePayload);
    expect(recordCashSale).not.toHaveBeenCalled();
  });

  it("charges an on account sale online without crediting the drawer", async () => {
    const order = onlineOrder();
    const chargeOrder = vi.fn(() => Promise.resolve());
    const recordCashSale = vi.fn();

    const result = await processCheckout({
      order,
      payload: basePayload,
      method: "on_account",
      createOrder: vi.fn(() =>
        Promise.resolve({ orderId: "42", orderNumber: "A-42" }),
      ),
      chargeOrder,
      enqueueOffline: vi.fn(),
      recordCashSale,
    });

    expect(result).toEqual({
      status: "online",
      orderId: 42,
      orderNumber: "A-42",
    });
    expect(chargeOrder).toHaveBeenCalledWith(
      expect.objectContaining({ orderId: "42", paymentMethod: "on_account" }),
    );
    expect(recordCashSale).not.toHaveBeenCalled();
  });

  it("does not queue a duplicate order when charging fails after creation", async () => {
    const enqueueOffline = vi.fn();
    const recordCashSale = vi.fn();
    const onOrderCreated = vi.fn();

    await expect(
      processCheckout({
        order: buildCheckoutOrder({
          id: "local-1",
          items,
          subtotal: 20,
          tax: 1.6,
          total: 21.6,
          customerId: 7,
          createdAt: "2026-05-06T00:00:00.000Z",
        }),
        payload: basePayload,
        method: "cash",
        createOrder: vi.fn(() => Promise.resolve({ orderId: "77" })),
        chargeOrder: vi.fn(() => Promise.reject(new Error("Network Error"))),
        enqueueOffline,
        recordCashSale,
        onOrderCreated,
      }),
    ).rejects.toMatchObject({ key: "payment.failed.unconfirmed" });

    expect(onOrderCreated).toHaveBeenCalledWith(77);
    expect(enqueueOffline).not.toHaveBeenCalled();
    expect(recordCashSale).not.toHaveBeenCalled();
  });

  it("does not queue cash orders rejected by the server (permanent 4xx)", async () => {
    const rejection = Object.assign(
      new Error("unexpected status 422: validation"),
      {
        statusCode: 422,
        name: "ApiError",
      },
    );

    await expect(
      processCheckout({
        order: buildCheckoutOrder({
          id: "local-1",
          items,
          subtotal: 20,
          tax: 1.6,
          total: 21.6,
          customerId: 7,
          createdAt: "2026-05-06T00:00:00.000Z",
        }),
        payload: basePayload,
        method: "cash",
        createOrder: vi.fn(() => Promise.reject(rejection)),
        chargeOrder: vi.fn(),
        enqueueOffline: vi.fn(),
        recordCashSale: vi.fn(),
      }),
    ).rejects.toMatchObject({ key: "payment.failed.saleRefused" });
  });

  it("queues cash orders on retryable server failures (5xx)", async () => {
    const outage = Object.assign(
      new Error("unexpected status 503: unavailable"),
      {
        statusCode: 503,
        name: "ApiError",
      },
    );
    const enqueueOffline = vi.fn();

    const result = await processCheckout({
      order: buildCheckoutOrder({
        id: "local-1",
        items,
        subtotal: 20,
        tax: 1.6,
        total: 21.6,
        customerId: 7,
        createdAt: "2026-05-06T00:00:00.000Z",
      }),
      payload: basePayload,
      method: "cash",
      createOrder: vi.fn(() => Promise.reject(outage)),
      chargeOrder: vi.fn(),
      enqueueOffline,
      recordCashSale: vi.fn(),
    });

    expect(result).toEqual({ status: "queued" });
    expect(enqueueOffline).toHaveBeenCalledWith(basePayload);
  });

  it("does not queue unverified card payments", async () => {
    await expect(
      processCheckout({
        order: buildCheckoutOrder({
          id: "local-1",
          items,
          subtotal: 20,
          tax: 1.6,
          total: 21.6,
          customerId: 7,
          createdAt: "2026-05-06T00:00:00.000Z",
        }),
        payload: basePayload,
        method: "card",
        createOrder: vi.fn(() => Promise.reject(new Error("Network Error"))),
        chargeOrder: vi.fn(),
        enqueueOffline: vi.fn(),
        recordCashSale: vi.fn(),
      }),
    ).rejects.toMatchObject({ key: "payment.failed.saleUnconfirmed" });
  });

  it("fails before charging when the server does not return an order id", async () => {
    const chargeOrder = vi.fn(() => Promise.resolve());
    const recordCashSale = vi.fn();

    await expect(
      processCheckout({
        order: buildCheckoutOrder({
          id: "local-1",
          items,
          subtotal: 20,
          tax: 1.6,
          total: 21.6,
          customerId: 7,
          createdAt: "2026-05-06T00:00:00.000Z",
        }),
        payload: basePayload,
        method: "card",
        createOrder: vi.fn(() => Promise.resolve({})),
        chargeOrder,
        enqueueOffline: vi.fn(),
        recordCashSale,
      }),
    ).rejects.toMatchObject({ key: "payment.failed.saleUnconfirmed" });

    expect(chargeOrder).not.toHaveBeenCalled();
    expect(recordCashSale).not.toHaveBeenCalled();
  });
});

describe("idempotency key scope", () => {
  it("gives two separate sales two different keys", async () => {
    const keys: string[] = [];
    const chargeOrder = vi.fn((request: { idempotencyKey: string }) => {
      keys.push(request.idempotencyKey);
      return Promise.resolve();
    });

    for (const id of ["local-1", "local-2"]) {
      await processCheckout({
        order: onlineOrder(id),
        payload: basePayload,
        method: "card",
        createOrder: vi.fn(() => Promise.resolve({ orderId: "1" })),
        chargeOrder,
        enqueueOffline: vi.fn(),
        recordCashSale: vi.fn(),
      });
    }

    expect(keys).toHaveLength(2);
    expect(keys[0]).not.toBe(keys[1]);
  });

  it("mints one UUID key per action, on the charge itself", async () => {
    const chargeOrder = vi.fn((_request: ChargeOrderRequest) =>
      Promise.resolve(),
    );
    await processCheckout({
      order: onlineOrder(),
      payload: basePayload,
      method: "cash",
      createOrder: vi.fn(() => Promise.resolve({ orderId: "9" })),
      chargeOrder,
      enqueueOffline: vi.fn(),
      recordCashSale: vi.fn(),
    });

    expect(chargeOrder).toHaveBeenCalledTimes(1);
    const [request] = chargeOrder.mock.calls[0];
    expect(request.idempotencyKey).toMatch(
      /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/,
    );
  });

  it("does not leak one sale's key into the next queued sale", async () => {
    // Two offline sales queued in one session must not be collapsed into one
    // server-side action by a shared key.
    const keys: string[] = [];
    for (const id of ["local-a", "local-b"]) {
      const order = onlineOrder(id);
      await processCheckout({
        order,
        payload: basePayload,
        method: "cash",
        createOrder: vi.fn(() => Promise.reject(new Error("Network Error"))),
        chargeOrder: vi.fn(),
        enqueueOffline: (payload) => {
          useOfflineQueueStore
            .getState()
            .enqueue(payload, { tender: buildOfflineTender("cash", order) });
          keys.push(
            useOfflineQueueStore.getState().queue.slice(-1)[0].idempotencyKey ?? "",
          );
        },
        recordCashSale: vi.fn(),
      });
    }

    expect(keys).toHaveLength(2);
    expect(keys[0]).not.toBe("");
    expect(keys[0]).not.toBe(keys[1]);
  });
});

describe("buildCashTender", () => {
  it("calculates cash tender change for valid received amount", () => {
    expect(buildCashTender("25.50", 21.6)).toEqual({
      received: 25.5,
      change: 3.9,
      canCharge: true,
    });
  });

  it("rejects malformed or insufficient cash tender", () => {
    expect(buildCashTender("abc", 21.6)).toEqual({
      received: 0,
      change: null,
      canCharge: false,
    });
    expect(buildCashTender("10", 21.6)).toEqual({
      received: 10,
      change: null,
      canCharge: false,
    });
  });
});

describe("a cash sale taken in more than one currency", () => {
  const saleCash = {
    tendered: [{ currency: "LBP", amount: 2_000_000, exchangeRate: "89500" }],
    change: [{ currency: "USD", amount: 0.74 }],
  };
  const order = () =>
    buildCheckoutOrder({
      id: "local-9",
      items,
      subtotal: 20,
      tax: 1.6,
      total: 21.6,
      customerId: 7,
      createdAt: "2026-05-06T00:00:00.000Z",
    });

  beforeEach(() => {
    useOfflineQueueStore.setState({ queue: [], online: true });
  });

  it("sends its lines with the charge and books them per currency", async () => {
    const chargeOrder = vi.fn(() => Promise.resolve());
    const recordCashSale = vi.fn();
    const recordSaleCash = vi.fn();

    await processCheckout({
      order: order(),
      payload: basePayload,
      method: "cash",
      createOrder: vi.fn(() => Promise.resolve({ orderId: "77" })),
      chargeOrder,
      enqueueOffline: vi.fn(),
      recordCashSale,
      saleCash,
      recordSaleCash,
    });

    expect(chargeOrder).toHaveBeenCalledWith({
      orderId: "77",
      paymentMethod: "cash",
      amountPaid: 21.6,
      cashTendered: saleCash.tendered,
      changeGiven: saleCash.change,
      idempotencyKey: expect.any(String),
    });
    expect(recordSaleCash).toHaveBeenCalledTimes(1);
    expect(recordCashSale).not.toHaveBeenCalled();
  });

  it("queues its lines with the tender offline, at the till's rates", async () => {
    const recordCashSale = vi.fn();
    const recordSaleCash = vi.fn();
    const queued = order();

    await processCheckout({
      order: queued,
      payload: basePayload,
      method: "cash",
      createOrder: vi.fn(() => Promise.reject(new Error("Network Error"))),
      chargeOrder: vi.fn(),
      enqueueOffline: (payload) => {
        useOfflineQueueStore
          .getState()
          .enqueue(payload, { tender: buildOfflineTender("cash", queued, { ...saleCash, orderExchangeRate: "89500" }) });
      },
      recordCashSale,
      saleCash,
      recordSaleCash,
    });

    const [entry] = useOfflineQueueStore.getState().queue;
    expect(entry.tender).toMatchObject({
      amountPaid: 21.6,
      cashTendered: saleCash.tendered,
      changeGiven: saleCash.change,
      orderExchangeRate: "89500",
    });
    expect(recordSaleCash).toHaveBeenCalledTimes(1);
    expect(recordCashSale).not.toHaveBeenCalled();
  });

  it("never sends lines with a card payment", async () => {
    const chargeOrder = vi.fn(() => Promise.resolve());
    await processCheckout({
      order: order(),
      payload: basePayload,
      method: "card",
      createOrder: vi.fn(() => Promise.resolve({ orderId: "78" })),
      chargeOrder,
      enqueueOffline: vi.fn(),
      recordCashSale: vi.fn(),
      saleCash,
      recordSaleCash: vi.fn(),
    });
    const sent = (chargeOrder.mock.calls[0] as unknown as [ChargeOrderRequest])[0];
    expect(sent).not.toHaveProperty("cashTendered");
  });
});
