import { installFakeLocks, removeFakeLocks } from "../../test/fakeLocks";
import { rememberDrawer } from "../open-session/drawerAccess";
import { activeCloseScope } from "./closeIdentity";
import { isRetryableTransportError } from "../../shared/utils/errorClassify";
import { useEmployeeSessionStore } from "../../shared/stores/employeeSessionStore";
import { useTerminalContextStore } from "../../shared/stores/terminalContextStore";
import { useSessionCloseQueueStore } from "../../shared/stores/sessionCloseQueueStore";
import { useOfflineQueueStore } from "../../shared/stores/offlineQueueStore";
import { SEND_LIMIT_MS } from "../offline-queue/sendLimit";
import { syncPendingSessionCloses } from "./sessionCloseQueueSync";
import { signInForClose } from "./closeTestIdentity";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useCashDrawerStore } from "../../shared/stores/cashDrawerStore";
import { useRegisterSessionStore } from "../../shared/stores/registerSessionStore";

const { mockListSessions, getCurrentSession } = vi.hoisted(() => ({
  mockListSessions: vi.fn(),
  getCurrentSession: vi.fn(),
}));
vi.mock("@voxire/api", async (original) => ({
  ...(await original<typeof import("@voxire/api")>()),
  createOneKitClient: () => ({ listSessions: mockListSessions, getCurrentSession }),
}));

import {
  buildCloseSessionPayload,
  closeSessionRequest,
  closeSessionWithFallback,
  CloseIdentityError,
  hasUnresolvedClose,
  InvalidCountedCashError,
  NoOpenRegisterSessionError,
  resolveOpenSessionId,
  resolveViewedSessionId,
} from "./closeSessionWorkflow";

beforeEach(() => {
  mockListSessions.mockReset();
  getCurrentSession.mockReset();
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
  afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
    useOfflineQueueStore.setState({ queue: [] });
  });
  const payload = { expected: 100, closingFloat: 95, variance: -5 };
  const store = useSessionCloseQueueStore;
  beforeEach(() => store.setState({ queue: [], receipts: [] }));

  it.each(["absent", "lost"])("requires the send lease for direct close when %s", async fault => {
    removeFakeLocks();
    vi.useFakeTimers();
    const write = localStorage.setItem.bind(localStorage);
    const denied = vi.spyOn(localStorage, "setItem").mockImplementation((key, text) => {
      if (fault === "absent" && key === "pos-sending:101") throw new Error("Storage unavailable");
      write(key, text);
    });
    const closeSession = vi.fn(async () => ({ replayed: false }));
    const verifyCount = vi.fn(async () => {
      localStorage.removeItem("pos-sending:101");
      return true;
    });
    try {
      const result = expect(closeSessionWithFallback({
        payload, closeSession, resolveSessionId: mockResolveSessionId, verifyCount,
      })).rejects.toThrow();
      await vi.advanceTimersByTimeAsync(1000);
      await result;
      expect(verifyCount).toHaveBeenCalledTimes(fault === "absent" ? 0 : 1);
      expect(store.getState().latest()).toEqual([]);
      expect(closeSession).not.toHaveBeenCalled();
    } finally {
      denied.mockRestore();
      installFakeLocks();
    }
  });

  it("blocks a conflicting stored payload ID even when its outer ID differs", async () => {
    const entry = store.getState().enqueue({ ...payload, sessionId: 42 }, { sessionId: 43 });
    store.getState().markFailed(entry.id, "Refused");
    await store.persist.rehydrate();
    const closeSession = vi.fn();
    await expect(closeSessionWithFallback({ payload, closeSession, resolveSessionId: mockResolveSessionId }))
      .rejects.toThrow();
    expect(closeSession).not.toHaveBeenCalled();
    expect(hasUnresolvedClose(42)).toBe(true);
    expect(hasUnresolvedClose(43)).toBe(true);
    expect(hasUnresolvedClose(44)).toBe(false);
  });

  it("scopes outstanding closes to the device before discovery and excludes receipts", () => {
    const entry = store.getState().enqueue({ ...payload, sessionId: 42 });
    expect(hasUnresolvedClose(null)).toBe(true);
    signInForClose(42, "8", 2);
    expect(hasUnresolvedClose(null)).toBe(false);
    signInForClose(42);
    store.getState().markSynced(entry.id);
    store.setState({ receipts: [{ id: entry.id, scope: entry.scope!, kind: "replay", countedAt: entry.queuedAt }] });
    expect(hasUnresolvedClose(42)).toBe(false);
    expect(hasUnresolvedClose(null)).toBe(false);
  });

  async function timedOutClose() {
    vi.useFakeTimers();
    let accept!: () => void;
    let refuse!: () => void;
    const delayed = new Promise<{ replayed: true }>((resolve, reject) => {
      accept = () => resolve({ replayed: true });
      refuse = () => reject(Object.assign(new Error("refused"), { statusCode: 403 }));
    });
    const closeSession = vi.fn(() => delayed);
    const result = closeSessionWithFallback({ payload, closeSession, resolveSessionId: mockResolveSessionId });
    await vi.advanceTimersByTimeAsync(SEND_LIMIT_MS + 1_000);
    expect(await result).toEqual({ status: "queued" });
    expect(closeSession).toHaveBeenCalledOnce();
    return { accept, refuse, entry: store.getState().queue[0] };
  }

  it("retains an exact failed close when a definitive rejection arrives after timeout", async () => {
    const { refuse, entry } = await timedOutClose();
    refuse();
    await vi.advanceTimersByTimeAsync(0);
    await store.persist.rehydrate();
    expect(store.getState().queue).toMatchObject([{ ...entry, status: "failed" }]);
    const resend = vi.fn();
    await syncPendingSessionCloses(resend);
    expect(resend).not.toHaveBeenCalled();
  });

  it("keeps a verified late success after Day Summary clears the session", async () => {
    const { accept, entry } = await timedOutClose();
    useRegisterSessionStore.getState().setStatus("none");
    accept();
    await vi.advanceTimersByTimeAsync(0);
    await store.persist.rehydrate();
    expect(store.getState().queue).toEqual([]);
    expect(store.getState().receipts).toMatchObject([{ id: entry.id, kind: "replay" }]);
    expect(useRegisterSessionStore.getState().status).toBe("none");
  });

  it("keeps the receipt when the first attempt is refused after a successful retry", async () => {
    const { refuse, entry } = await timedOutClose();
    if (!entry.scope) throw new Error("Missing original scope");
    store.getState().retry(entry.id);
    expect(store.getState().recordReceipt({
      id: entry.id, scope: entry.scope, kind: "replay", countedAt: entry.queuedAt,
    }, entry)).toBe(true);
    refuse();
    await vi.advanceTimersByTimeAsync(0);
    await store.persist.rehydrate();
    expect(store.getState().queue).toEqual([]);
    expect(store.getState().receipts).toMatchObject([{ id: entry.id, kind: "replay" }]);
  });

  it("does not mutate a replacement after a stale refusal", async () => {
    const { refuse, entry } = await timedOutClose();
    const replacement = { ...entry, payload: { ...entry.payload, closingFloat: 77 } };
    store.setState({ queue: [replacement] });
    refuse();
    await vi.advanceTimersByTimeAsync(0);
    await store.persist.rehydrate();
    expect(store.getState().queue).toEqual([replacement]);
  });

  it.each([true, false])("leaves both tenants untouched when a reply arrives in a different business (success %s)", async (success) => {
    const { accept, refuse, entry } = await timedOutClose();
    const key = (business: number) => `pos-scoped-session-closes:${business}:closes:${entry.id}`;
    const original = localStorage.getItem(key(101));
    expect(original).toBe(JSON.stringify(entry));
    signInForClose(42, "8", 1, 202);
    const other = JSON.stringify({ ...entry, businessId: "202" });
    localStorage.setItem(key(202), other);
    if (success) accept();
    else refuse();
    await vi.advanceTimersByTimeAsync(0);
    expect(localStorage.getItem(key(101))).toEqual(original);
    expect(localStorage.getItem(key(202))).toEqual(other);
    signInForClose(42);
  });

  it("keeps the original refused count for review if the PIN changed during POST", async () => {
    await expect(closeSessionWithFallback({
      payload, resolveSessionId: mockResolveSessionId,
      closeSession: async () => {
        signInForClose(42, "10");
        throw Object.assign(new Error("refused"), { statusCode: 422 });
      },
    })).rejects.toThrow(CloseIdentityError);
    await store.persist.rehydrate();
    expect(store.getState().queue).toMatchObject([{ scope: { userId: "8" }, payload, status: "failed" }]);
  });

  it("stops a close when sales arrive during verification", async () => {
    const closeSession = vi.fn();
    await expect(closeSessionWithFallback({
      payload, closeSession,
      resolveSessionId: async () => {
        useOfflineQueueStore.getState().enqueue({ sessionId: "42", items: [] });
        return 42;
      },
    })).rejects.toThrow();
    expect(closeSession).not.toHaveBeenCalled();
    expect(store.getState().queue).toEqual([]);
  });

  it("stops if a competing close appears during verification", async () => {
    const closeSession = vi.fn();
    await expect(closeSessionWithFallback({
      payload, closeSession,
      resolveSessionId: async () => {
        store.getState().enqueue({ ...payload, sessionId: 42, closingFloat: 30 });
        return 42;
      },
    })).rejects.toThrow();
    expect(closeSession).not.toHaveBeenCalled();
    expect(store.getState().queue).toMatchObject([{ payload: { closingFloat: 30 } }]);
  });

  it("does not POST if storage refuses a reservation", async () => {
    const write = localStorage.setItem.bind(localStorage);
    const refused = vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
      if (key.startsWith('pos-scoped-session-closes:')) throw new DOMException('Storage full', 'QuotaExceededError');
      write(key, value);
    });
    const closeSession = vi.fn();
    await expect(closeSessionWithFallback({ payload, closeSession, resolveSessionId: mockResolveSessionId })).rejects.toThrow();
    refused.mockRestore();
    expect(closeSession).not.toHaveBeenCalled();
    expect(store.getState().queue).toEqual([]);
  });

  it("retains the exact request if the receipt cannot be stored", async () => {
    const write = localStorage.setItem.bind(localStorage);
    const refused = vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
      if (value.includes('"kind":"replay"')) throw new DOMException('Storage full', 'QuotaExceededError');
      write(key, value);
    });
    const closeSession = vi.fn(async () => ({ replayed: true }));
    expect(await closeSessionWithFallback({ payload, closeSession, resolveSessionId: mockResolveSessionId }))
      .toEqual({ status: 'queued' });
    refused.mockRestore();
    await store.persist.rehydrate();
    expect(store.getState().queue).toMatchObject([{ payload: { ...payload, sessionId: 42 }, status: 'pending' }]);
    expect(store.getState().receipts).toEqual([]);
  });

  it("refuses to turn a reset modern till into a locationless close", async () => {
    useEmployeeSessionStore.getState().endSession();
    useTerminalContextStore.getState().clearTerminalContext();
    getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: "42", locationId: "4" } });
    const closeSession = vi.fn();
    await expect(closeSessionWithFallback({ payload, closeSession })).rejects.toThrow(CloseIdentityError);
    expect(closeSession).not.toHaveBeenCalled();
  });

  it("persists before POST and retains a blind replay on reload", async () => {
    let reserved = false;
    const result = await closeSessionWithFallback({
      payload, resolveSessionId: mockResolveSessionId,
      closeSession: async () => {
        await store.persist.rehydrate();
        reserved = store.getState().queue[0]?.status === "syncing";
        return { replayed: true };
      },
    });
    expect(reserved).toBe(true);
    expect(result.status).toBe("online");
    expect(store.getState().queue).toEqual([]);
    expect(store.getState().receipts).toMatchObject([{ kind: "replay", scope: { userId: "8" } }]);
  });

  it.each([true, false])("binds a verified locationless account (success %s)", async (success) => {
    useEmployeeSessionStore.getState().endSession();
    useTerminalContextStore.getState().clearTerminalContext();
    getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: "42" } });
    const result = closeSessionWithFallback({
      payload,
      closeSession: async () => {
        if (!success) throw new Error("offline");
        return { replayed: true };
      },
    });
    if (success) await expect(result).resolves.toEqual({ status: "online" });
    else await expect(result).resolves.toEqual({ status: 'queued' });
    const state = store.getState();
    expect(success ? state.receipts : state.queue).toMatchObject([{ scope: { kind: 'device', accountId: '1' } }]);
  });

  it("preserves the local drawer when the server reports no open session", async () => {
    getCurrentSession.mockResolvedValue({ hasOpenSession: false });
    const closeSession = vi.fn();
    await expect(closeSessionWithFallback({ payload, closeSession })).rejects.toThrow(NoOpenRegisterSessionError);
    expect(closeSession).not.toHaveBeenCalled();
    expect(useRegisterSessionStore.getState().activeSession?.id).toBe(42);
  });

  it("blocks a different server location before posting", async () => {
    getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: "42", locationId: "5" } });
    const closeSession = vi.fn();
    await expect(closeSessionWithFallback({ payload, closeSession })).rejects.toThrow(CloseIdentityError);
    expect(closeSession).not.toHaveBeenCalled();
  });

  it.each([true, false])("never assigns an in-flight close to a replacement PIN (success %s)", async (success) => {
    const result = closeSessionWithFallback({
      payload, resolveSessionId: mockResolveSessionId,
      closeSession: async () => {
        signInForClose(42, "10");
        if (!success) throw new Error("offline");
        return { replayed: true };
      },
    });
    await expect(result).rejects.toThrow(CloseIdentityError);
    expect(store.getState().queue).toMatchObject([{ scope: { userId: "8" } }]);
    expect(useSessionCloseQueueStore.getState().receipts).toEqual([]);
  });

  it("closes online without queueing when the API succeeds", async () => {
    const closeSession = vi.fn(async () => ({}));

    const payload = buildCloseSessionPayload({
      expected: 100,
      actualInput: "95",
    });
    const result = await closeSessionWithFallback({
      payload,
      closeSession,
      resolveSessionId: mockResolveSessionId,
    });

    expect(result).toEqual({ status: "online" });
    expect(closeSession).toHaveBeenCalledWith({ id: "42", closingFloat: 95 }, activeCloseScope(), "verified_current");
  });

  it("durably queues the close payload with its session id when the API fails", async () => {
    const payload = buildCloseSessionPayload({
      expected: 100,
      actualInput: "95",
    });
    const closeSession = vi.fn(async () => {
      throw new Error("offline");
    });

    const result = await closeSessionWithFallback({
      payload,
      closeSession,
      resolveSessionId: mockResolveSessionId,
    });

    expect(result).toEqual({ status: "queued" });
    expect(store.getState().queue).toMatchObject([{ payload: { ...payload, sessionId: 42 }, status: "pending" }]);
  });

  it("does not queue when no open session exists (permanent condition)", async () => {
    const closeSession = vi.fn(async () => ({}));

    await expect(
      closeSessionWithFallback({
        payload: buildCloseSessionPayload({ expected: 100, actualInput: "95" }),
        closeSession,
        resolveSessionId: async () => {
          throw new Error("No open register session found.");
        },
      }),
    ).rejects.toThrow("No open register session found.");
  });

  it("rethrows permanent server rejections instead of queueing them", async () => {
    const rejection = Object.assign(new Error("unexpected status 422"), {
      statusCode: 422,
    });

    await expect(
      closeSessionWithFallback({
        payload: buildCloseSessionPayload({ expected: 100, actualInput: "95" }),
        isFormMounted: () => true,
        closeSession: vi.fn(async () => {
          throw rejection;
        }),
        resolveSessionId: mockResolveSessionId,
      }),
    ).rejects.toThrow("unexpected status 422");
    expect(store.getState().queue).toEqual([]);
  });
});

describe("drawer reads", () => {
  const own = { id: "42", staffId: "1", locationId: "4", status: "open" };
  it("uses positive evidence for view access without changing drawer state", async () => {
    signInForClose(42);
    useRegisterSessionStore.setState({ activeSession: null, status: "unknown" });
    mockListSessions.mockResolvedValue({ sessions: [{ ...own, staffId: "8" }, own] });
    await expect(resolveViewedSessionId()).resolves.toBe(42);
    expect(getCurrentSession).not.toHaveBeenCalled();
    expect(useRegisterSessionStore.getState().status).toBe("unknown");
    expect(useCashDrawerStore.getState().sessionId).toBeNull();
  });

  it.each([[], [{ ...own, id: "43" }], [{ ...own, locationId: "3" }], [own, own]].map(sessions => ({ sessions })))(
    "never substitutes a missing, ambiguous or different drawer %j", async (response) => {
      signInForClose(42);
      mockListSessions.mockResolvedValue(response);
      await expect(resolveViewedSessionId()).rejects.toThrow();
      expect(useRegisterSessionStore.getState().activeSession?.id).toBe(42);
    }
  );
});

describe("resolveOpenSessionId", () => {
  beforeEach(() => {
    signInForClose(42);
    const scope = activeCloseScope() ?? undefined;
    if (scope) rememberDrawer(scope);
    useRegisterSessionStore.getState().setActiveSession({ id: 42, openingFloat: 75, scope });
    useSessionCloseQueueStore.setState({ queue: [], receipts: [] });
  });

  it("verifies the exact drawer, even beyond the first page", async () => {
    getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: "42", locationId: "4" } });
    await expect(resolveOpenSessionId()).resolves.toBe(42);
    expect(mockListSessions).not.toHaveBeenCalled();
  });

  it.each([
    { hasOpenSession: true, session: { id: "43", locationId: "4" } },
    { hasOpenSession: true, session: { id: "42" } },
    { hasOpenSession: false },
    {},
  ])("never replaces or clears a drawer on disagreement %j", async (response) => {
    getCurrentSession.mockResolvedValue(response);
    const register = useRegisterSessionStore.getState();
    const drawer = useCashDrawerStore.getState();
    const failure = await resolveOpenSessionId().catch(error => error);
    expect(failure).toBeInstanceOf(Error);
    expect(isRetryableTransportError(failure)).toBe(false);
    expect(useRegisterSessionStore.getState().activeSession).toBe(register.activeSession);
    expect(useRegisterSessionStore.getState().status).toBe("unknown");
    expect(useCashDrawerStore.getState()).toBe(drawer);
  });

  it("permits offline trade only for the same verified owner and drawer", async () => {
    getCurrentSession.mockRejectedValue(new TypeError("Failed to fetch"));
    await expect(resolveOpenSessionId()).resolves.toBe(42);
    signInForClose(42, "9", 7, 202);
    await expect(resolveOpenSessionId()).rejects.toThrow();
  });

  it("does not queue a transaction on access refusal or stale transport error", async () => {
    getCurrentSession.mockRejectedValueOnce(Object.assign(new Error("Forbidden"), { statusCode: 403 }));
    await expect(resolveOpenSessionId()).rejects.toMatchObject({ statusCode: 409 });
  });

  it("rejects a dropped connection after the session changes", async () => {
    getCurrentSession.mockImplementationOnce(async () => {
      signInForClose(43);
      throw new TypeError("Failed to fetch");
    });
    await expect(resolveOpenSessionId()).rejects.toMatchObject({ statusCode: 409 });
  });

  it("rejects a close reserved while the drawer is being verified", async () => {
    getCurrentSession.mockImplementationOnce(async () => {
      useSessionCloseQueueStore.getState().enqueue({ sessionId: 42, closingFloat: 1, expected: 1, variance: 0 });
      return { hasOpenSession: true, session: { id: "42", locationId: "4" } };
    });
    await expect(resolveOpenSessionId()).rejects.toMatchObject({ statusCode: 409 });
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
