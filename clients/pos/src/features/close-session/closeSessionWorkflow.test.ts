import { useEmployeeSessionStore } from "../../shared/stores/employeeSessionStore";
import { useTerminalContextStore } from "../../shared/stores/terminalContextStore";
import { useSessionCloseQueueStore } from "../../shared/stores/sessionCloseQueueStore";
import { noteOtherCount } from "./closeCounts";
import { signInForClose } from "./closeTestIdentity";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useCashDrawerStore } from "../../shared/stores/cashDrawerStore";
import { useRegisterSessionStore } from "../../shared/stores/registerSessionStore";
import { useUserStore } from "../../shared/stores/userStore";

const { mockListSessions } = vi.hoisted(() => ({ mockListSessions: vi.fn() }));
vi.mock("@voxire/api", async (original) => ({
  ...(await original<typeof import("@voxire/api")>()),
  createOneKitClient: () => ({ listSessions: mockListSessions }),
}));

import {
  buildCloseSessionPayload,
  closeSessionRequest,
  closeSessionWithFallback,
  InvalidCountedCashError,
  NoOpenRegisterSessionError,
  resolveOpenSessionId,
} from "./closeSessionWorkflow";

beforeEach(() => {
  mockListSessions.mockReset();
  useRegisterSessionStore.setState({ status: "unknown", activeSession: null });
  useCashDrawerStore.setState({
    sessionId: null,
    openingFloat: 0,
    movements: [],
    opened: false,
  });
});

const mockResolveSessionId = async (): Promise<number> => 42;

describe("closeSessionWithFallback", () => {
  beforeEach(() => signInForClose(42));
  const payload = { expected: 100, closingFloat: 95, variance: -5 };

  it.each([true, false])("keeps a locationless account online only (success %s)", async (success) => {
    useEmployeeSessionStore.getState().endSession();
    useTerminalContextStore.getState().clearTerminalContext();
    mockListSessions.mockResolvedValue({ sessions: [{ id: "42", staffId: "1", status: "open" }] });
    const enqueue = vi.fn();
    const result = closeSessionWithFallback({
      payload, enqueue,
      closeSession: async (sent) => {
        if (!success) throw new Error("offline");
        noteOtherCount(sent, [{ currency: "USD", counted: 5 }]);
      },
    });
    if (success) await expect(result).resolves.toEqual({ status: "online" });
    else await expect(result).rejects.toThrow("offline");
    expect(enqueue).not.toHaveBeenCalled();
    expect(useSessionCloseQueueStore.getState().receipts).toEqual([]);
  });

  it("preserves an active drawer omitted from the recent sessions page", async () => {
    mockListSessions.mockResolvedValue({ sessions: [] });
    const closeSession = vi.fn();
    await expect(closeSessionWithFallback({ payload, closeSession, enqueue: vi.fn() })).rejects.toThrow(NoOpenRegisterSessionError);
    expect(closeSession).not.toHaveBeenCalled();
    expect(useRegisterSessionStore.getState().activeSession?.id).toBe(42);
  });

  it("blocks a different server location before posting", async () => {
    mockListSessions.mockResolvedValue({ sessions: [{ id: "42", staffId: "1", locationId: "5", status: "open" }] });
    const closeSession = vi.fn();
    await expect(closeSessionWithFallback({ payload, closeSession, enqueue: vi.fn() })).rejects.toThrow(NoOpenRegisterSessionError);
    expect(closeSession).not.toHaveBeenCalled();
  });

  it.each([true, false])("never assigns an in-flight close to a replacement PIN (success %s)", async (success) => {
    const enqueue = vi.fn();
    const result = closeSessionWithFallback({
      payload, enqueue, resolveSessionId: mockResolveSessionId,
      closeSession: async (sent) => {
        signInForClose(42, "10");
        if (!success) throw new Error("offline");
        noteOtherCount(sent, [{ currency: "USD", counted: 5 }], { userId: "10" });
      },
    });
    await expect(result).rejects.toThrow(NoOpenRegisterSessionError);
    expect(enqueue).not.toHaveBeenCalled();
    expect(useSessionCloseQueueStore.getState().receipts).toEqual([]);
  });

  it("closes online without queueing when the API succeeds", async () => {
    const closeSession = vi.fn(async () => undefined);
    const enqueue = vi.fn();

    const payload = buildCloseSessionPayload({
      expected: 100,
      actualInput: "95",
    });
    const result = await closeSessionWithFallback({
      payload,
      closeSession,
      enqueue,
      resolveSessionId: mockResolveSessionId,
    });

    expect(result).toEqual({ status: "online" });
    expect(closeSession).toHaveBeenCalledWith({ id: "42", closingFloat: 95 });
    expect(enqueue).not.toHaveBeenCalled();
  });

  it("durably queues the close payload with its session id when the API fails", async () => {
    const payload = buildCloseSessionPayload({
      expected: 100,
      actualInput: "95",
    });
    const closeSession = vi.fn(async () => {
      throw new Error("offline");
    });
    const enqueue = vi.fn();

    const result = await closeSessionWithFallback({
      payload,
      closeSession,
      enqueue,
      resolveSessionId: mockResolveSessionId,
    });

    expect(result).toEqual({ status: "queued" });
    expect(enqueue).toHaveBeenCalledWith({ ...payload, sessionId: 42 });
  });

  it("does not queue when no open session exists (permanent condition)", async () => {
    const closeSession = vi.fn(async () => undefined);
    const enqueue = vi.fn();

    await expect(
      closeSessionWithFallback({
        payload: buildCloseSessionPayload({ expected: 100, actualInput: "95" }),
        closeSession,
        enqueue,
        resolveSessionId: async () => {
          throw new Error("No open register session found.");
        },
      }),
    ).rejects.toThrow("No open register session found.");

    expect(enqueue).not.toHaveBeenCalled();
  });

  it("rethrows permanent server rejections instead of queueing them", async () => {
    const rejection = Object.assign(new Error("unexpected status 422"), {
      statusCode: 422,
    });
    const enqueue = vi.fn();

    await expect(
      closeSessionWithFallback({
        payload: buildCloseSessionPayload({ expected: 100, actualInput: "95" }),
        closeSession: vi.fn(async () => {
          throw rejection;
        }),
        enqueue,
        resolveSessionId: mockResolveSessionId,
      }),
    ).rejects.toThrow("unexpected status 422");

    expect(enqueue).not.toHaveBeenCalled();
  });
});

describe("resolveOpenSessionId", () => {
  it("selects the authenticated staff member session from a business-wide list", async () => {
    useUserStore.setState({ userId: "7" });
    mockListSessions.mockResolvedValue({
      sessions: [
        { id: "99", staffId: "8", status: "open", openingFloat: 100 },
        {
          id: "42",
          staffId: "7",
          status: "open",
          openingFloat: 50,
          openedAt: "2026-11-26T12:00:00Z",
        },
      ],
    });

    await expect(resolveOpenSessionId()).resolves.toBe(42);
    expect(useRegisterSessionStore.getState().status).toBe("open");
    expect(useRegisterSessionStore.getState().activeSession).toEqual({
      id: 42,
      openingFloat: 50,
      openedAt: "2026-11-26T12:00:00Z",
    });
    expect(useCashDrawerStore.getState().sessionId).toBe(42);
    expect(useCashDrawerStore.getState().openingFloat).toBe(50);
  });

  it("does not fall back to another staff member when no matching session exists", async () => {
    useUserStore.setState({ userId: "7" });
    useRegisterSessionStore.setState({
      status: "open",
      activeSession: { id: 42, openingFloat: 50 },
    });
    mockListSessions.mockResolvedValue({
      sessions: [{ id: "99", staffId: "8", status: "open" }],
    });

    await expect(resolveOpenSessionId()).rejects.toBeInstanceOf(
      NoOpenRegisterSessionError,
    );
    expect(useRegisterSessionStore.getState().status).toBe("none");
    expect(useRegisterSessionStore.getState().activeSession).toBeNull();
  });

  it("leaves the recorded status alone when the list cannot be reached", async () => {
    useUserStore.setState({ userId: "7" });
    useRegisterSessionStore.setState({ status: "open" });
    mockListSessions.mockRejectedValue(new TypeError("Failed to fetch"));

    await expect(resolveOpenSessionId()).rejects.toThrow("Failed to fetch");
    expect(useRegisterSessionStore.getState().status).toBe("open");
  });
});

describe("buildCloseSessionPayload", () => {
  it("builds a finite close payload and variance from cash input", () => {
    expect(
      buildCloseSessionPayload({ expected: 100, actualInput: "95.50" }),
    ).toEqual({
      closingFloat: 95.5,
      expected: 100,
      variance: -4.5,
    });
  });

  it("rejects malformed actual cash input", () => {
    expect(() =>
      buildCloseSessionPayload({ expected: 100, actualInput: "abc" }),
    ).toThrow("Enter a valid counted cash amount.");
  });

  it("normalizes invalid expected cash to zero", () => {
    expect(
      buildCloseSessionPayload({ expected: Number.NaN, actualInput: "10" }),
    ).toEqual({
      closingFloat: 10,
      expected: 0,
      variance: 10,
    });
  });
});

describe("counting each currency at close", () => {
  const counts = [
    { currency: "LBP", minorUnits: 2, input: "890000" },
    { currency: "KWD", minorUnits: 3, input: "3.075" },
    { currency: "EUR", minorUnits: 2, input: "  " },
  ];

  it("keeps every counted currency and leaves a blank one uncounted", () => {
    const payload = buildCloseSessionPayload({ expected: 80, actualInput: "79.5", counts });

    expect(payload.counts).toEqual([
      { currency: "LBP", counted: 890000 },
      { currency: "KWD", counted: 3.075 },
    ]);
    expect(closeSessionRequest(7, payload)).toEqual({
      id: "7",
      closingFloat: 79.5,
      counts: [
        { currency: "LBP", counted: 890000 },
        { currency: "KWD", counted: 3.075 },
      ],
    });
  });

  it("sends no counts when only the session currency was counted", () => {
    const payload = buildCloseSessionPayload({ expected: 80, actualInput: "80", counts: [counts[2]] });

    expect(payload.counts).toBeUndefined();
    expect(closeSessionRequest(7, payload)).toEqual({ id: "7", closingFloat: 80 });
  });

  it("refuses a count with more decimals than its currency takes, or below zero", () => {
    expect(() =>
      buildCloseSessionPayload({
        expected: 80,
        actualInput: "80",
        counts: [{ currency: "LBP", minorUnits: 2, input: "890000.005" }],
      }),
    ).toThrow(InvalidCountedCashError);
    expect(() =>
      buildCloseSessionPayload({
        expected: 80,
        actualInput: "80",
        counts: [{ currency: "KWD", minorUnits: 3, input: "-1" }],
      }),
    ).toThrow(InvalidCountedCashError);
    expect(() =>
      buildCloseSessionPayload({
        expected: 80,
        actualInput: "80",
        counts: [{ currency: "LBP", minorUnits: 2, input: "1e-3" }],
      }),
    ).toThrow(InvalidCountedCashError);
    // Three decimals are fine for the dinar.
    expect(
      buildCloseSessionPayload({
        expected: 80,
        actualInput: "80",
        counts: [{ currency: "KWD", minorUnits: 3, input: "3.075" }],
      }).counts,
    ).toEqual([{ currency: "KWD", counted: 3.075 }]);
  });
});
