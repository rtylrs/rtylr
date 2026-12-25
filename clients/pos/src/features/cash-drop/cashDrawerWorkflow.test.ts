import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  processCashDrawerAction,
  recordCashDrawerAction,
} from "./cashDrawerWorkflow";
import { NoOpenRegisterSessionError } from "../close-session/closeSessionWorkflow";
import { useCashMovementQueueStore, type CashMovementPayload } from "../../shared/stores/cashMovementQueueStore";
import { openTradeDrawer, resetTradeDrawer } from "./tradeFixture";

beforeEach(() => {
  resetTradeDrawer();
  openTradeDrawer();
});
afterEach(resetTradeDrawer);

const actions = () => ({
  openDrawer: vi.fn(),
  cashDrop: vi.fn(),
  paidOut: vi.fn(),
  paidIn: vi.fn(),
});

const context = {
  branchId: 1,
  terminalId: 2,
  employeeId: 3,
  activeSessionId: 10,
  operatorToken: "signed.employee.token",
  resolveSessionId: vi.fn(async () => 10),
};

describe("recordCashDrawerAction", () => {
  it("rejects a stale local float without resetting movements", () => {
    const drawer = actions();

    expect(() => recordCashDrawerAction({
      action: "float",
      amountInput: "125.50",
      reason: "",
      drawer,
    })).toThrow();
    expect(drawer.openDrawer).not.toHaveBeenCalled();
  });

  it("rejects non-finite amounts before mutating drawer state", () => {
    const drawer = actions();

    expect(() =>
      recordCashDrawerAction({
        action: "paid_in",
        amountInput: "abc",
        reason: "Correction",
        drawer,
      }),
    ).toThrow("Enter a valid amount greater than zero.");
    expect(drawer.paidIn).not.toHaveBeenCalled();
  });

  it("requires a reason for manual cash movements", () => {
    const drawer = actions();

    expect(() =>
      recordCashDrawerAction({
        action: "drop",
        amountInput: "20",
        reason: "   ",
        drawer,
      }),
    ).toThrow("Enter a reason for this cash movement.");
    expect(drawer.cashDrop).not.toHaveBeenCalled();
  });

  it("records a cash drop with trimmed reason", () => {
    const drawer = actions();

    const result = recordCashDrawerAction({
      action: "drop",
      amountInput: "20",
      reason: " Safe deposit ",
      drawer,
    });

    expect(result).toEqual({ amount: 20, message: "Cash drop recorded" });
    expect(drawer.cashDrop).toHaveBeenCalledWith(20, "Safe deposit");
  });
});

describe("processCashDrawerAction", () => {
  it("records a manual cash movement on confirmed sync", async () => {
    const drawer = actions();
    const syncMovement = vi.fn(async () => undefined);
    const enqueueMovement = vi.fn(useCashMovementQueueStore.getState().enqueue);

    const resolveSessionId = vi.fn(async () => 10);

    const result = await processCashDrawerAction({
      action: "paid_out",
      amountInput: "15",
      reason: "Petty cash",
      drawer,
      context: { ...context, resolveSessionId },
      syncMovement,
      enqueueMovement,
    });

    expect(result).toEqual({ amount: 15, message: "Paid out", queued: false });
    // The drawer keeps what the entry's slip prints, under the id the server gets.
    const sent = (syncMovement.mock.calls[0] as unknown[])[1] as CashMovementPayload;
    expect(drawer.paidOut).toHaveBeenCalledWith(15, "Petty cash", undefined, {
      clientEntryId: sent.client_entry_id,
      employeeId: 3,
      kind: "paid_out",
      method: "cash",
      occurredAt: sent.occurred_at,
      currency: undefined,
      supplierName: undefined,
      referenceNumber: undefined,
      receiptName: undefined,
      description: undefined,
      cashierName: expect.anything(),
    });

    const expectedPayload: CashMovementPayload = {
      branch_id: 1,
      terminal_id: 2,
      session_id: 10,
      employee_id: 3,
      amount: 15,
      reason: "Petty cash",
      client_entry_id: expect.any(String),
      occurred_at: expect.any(String),
      operator_token: "signed.employee.token",
    };
    expect(syncMovement).toHaveBeenCalledWith("paid_out", expectedPayload, "101");
    expect(useCashMovementQueueStore.getState().latest()).toEqual([]);
  });

  it("enqueues manual cash movements when backend sync fails", async () => {
    const drawer = actions();
    const enqueueMovement = vi.fn(useCashMovementQueueStore.getState().enqueue);
    const resolveSessionId = vi.fn(async () => 10);

    const result = await processCashDrawerAction({
      action: "drop",
      amountInput: "20",
      reason: "Safe deposit",
      drawer,
      context: { ...context, resolveSessionId },
      syncMovement: vi.fn(async () => {
        throw new Error("offline");
      }),
      enqueueMovement,
    });

    expect(result).toEqual({
      amount: 20,
      message: "Cash drop recorded",
      queued: true,
    });
    expect(drawer.cashDrop).toHaveBeenCalledWith(20, "Safe deposit", undefined, expect.objectContaining({ kind: "drop" }));
    expect(enqueueMovement).toHaveBeenCalledWith({
      reserve: true,
      businessId: "101",
      action: "drop",
      payload: expect.objectContaining({
        branch_id: 1,
        amount: 20,
        session_id: 10,
      }),
    });
  });

  it("queues the same entry id the failed online attempt sent", async () => {
    const syncMovement = vi.fn(async (_action: string, _payload: CashMovementPayload) => {
      throw new Error("offline");
    });
    const enqueueMovement = vi.fn(useCashMovementQueueStore.getState().enqueue);

    await processCashDrawerAction({
      action: "paid_out",
      amountInput: "7.50",
      reason: "Ice",
      drawer: actions(),
      context,
      syncMovement,
      enqueueMovement,
    });

    const sent = syncMovement.mock.calls[0][1];
    const queued = enqueueMovement.mock.calls[0][0].payload;
    expect(sent.client_entry_id).toMatch(/^[0-9a-f-]{36}$/);
    expect(queued.client_entry_id).toBe(sent.client_entry_id);
    expect(queued.occurred_at).toBe(sent.occurred_at);
  });

  it("queues the PIN employee token with the entry", async () => {
    const enqueueMovement = vi.fn(useCashMovementQueueStore.getState().enqueue);

    await processCashDrawerAction({
      action: "drop",
      amountInput: "3",
      reason: "Safe",
      drawer: actions(),
      context,
      syncMovement: vi.fn(async () => {
        throw new Error("offline");
      }),
      enqueueMovement,
    });

    const queued = enqueueMovement.mock.calls[0][0].payload;
    expect(queued.operator_token).toBe("signed.employee.token");
  });

  it("gives every new entry its own id", async () => {
    const syncMovement = vi.fn(async (_action: string, _payload: CashMovementPayload) => undefined);
    const run = () =>
      processCashDrawerAction({
        action: "drop",
        amountInput: "5",
        reason: "Safe",
        drawer: actions(),
        context,
        syncMovement,
        enqueueMovement: vi.fn(useCashMovementQueueStore.getState().enqueue),
      });
    await run();
    await run();
    expect(syncMovement.mock.calls[0][1].client_entry_id).not.toBe(
      syncMovement.mock.calls[1][1].client_entry_id,
    );
  });

  it("does not mutate or enqueue when no register session is open", async () => {
    const drawer = actions();
    const enqueueMovement = vi.fn(useCashMovementQueueStore.getState().enqueue);

    await expect(
      processCashDrawerAction({
        action: "drop",
        amountInput: "20",
        reason: "Safe deposit",
        drawer,
        context: {
          ...context,
          resolveSessionId: async () => {
            throw new NoOpenRegisterSessionError();
          },
        },
        syncMovement: vi.fn(),
        enqueueMovement,
      }),
    ).rejects.toThrow("No open register session found.");

    expect(drawer.cashDrop).not.toHaveBeenCalled();
    expect(useCashMovementQueueStore.getState().latest()).toEqual([]);
  });

  it("rolls back the local drawer when the server definitively rejects a movement", async () => {
    const drawer = actions();
    const enqueueMovement = vi.fn(useCashMovementQueueStore.getState().enqueue);
    const rejection = Object.assign(new Error("permission denied"), {
      statusCode: 403,
    });

    await expect(
      processCashDrawerAction({
        action: "paid_out",
        amountInput: "15",
        reason: "Petty cash",
        drawer,
        context: {
          ...context,
          resolveSessionId: async () => 10,
        },
        syncMovement: vi.fn(async () => {
          throw rejection;
        }),
        enqueueMovement,
      }),
    ).rejects.toBe(rejection);

    expect(drawer.paidOut).not.toHaveBeenCalled();
    expect(useCashMovementQueueStore.getState().latest()).toEqual([]);
  });

  it("does not sync opening float as a cash movement", async () => {
    const drawer = actions();
    const syncMovement = vi.fn();

    await expect(processCashDrawerAction({
      action: "float",
      amountInput: "100",
      reason: "",
      drawer,
      context,
      syncMovement,
      enqueueMovement: vi.fn(useCashMovementQueueStore.getState().enqueue),
    })).rejects.toThrow();

    expect(drawer.openDrawer).not.toHaveBeenCalled();
    expect(syncMovement).not.toHaveBeenCalled();
  });
});
