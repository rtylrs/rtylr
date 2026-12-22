import { canUseOffline, forgetDrawer, invalidateDrawer } from "../open-session/drawerAccess";
import { createOneKitClient, resolveTenantBusinessId } from "@voxire/api";
import { ApiError, SessionServiceClient } from "@voxire/voxie/pos/session/v1/client";
import type { CloseSessionRequest, CloseSessionResponse } from "@voxire/voxie/pos/session/v1/types";
import { readsAsLostConnection, isRetryableTransportError } from "../../shared/utils/errorClassify";
import { typedDecimals } from "../../shared/utils/decimals";
import { getI18n } from "react-i18next";
import { useRegisterSessionStore } from "../../shared/stores/registerSessionStore";
import { useUserStore } from "../../shared/stores/userStore";
import { trustedSessionId, drawerOwner, hasCloseAccount, activeCloseScope, canCloseWithoutOperator, canRetryClose, closeIdentity, subscribeCloseIdentity } from "./closeIdentity";
import { receiptKind } from "./closeCounts";
import { sameQueuedClose, useSessionCloseQueueStore } from "../../shared/stores/sessionCloseQueueStore";
import { pendingMoneyAtClose, submitInCloseTurn } from "../offline-queue/sendQueues";
import { hasTurn } from "../offline-queue/tabTurn";
import { withinLimit } from "../offline-queue/sendLimit";
import { TranslatableError } from "../../shared/utils/translatableError";
import type { CloseScope } from "./closeIdentity";

const sessionClient = createOneKitClient(SessionServiceClient, "pos");

/** The cash counted in one of the drawer's other currencies. */
export interface CurrencyCount {
  currency: string;
  counted: number;
}

export interface SessionClosePayload {
  /** Counted in the session's own currency. */
  closingFloat: number;
  expected: number;
  variance: number;
  /** Counted in each of the drawer's other currencies; one left out is not counted. */
  counts?: CurrencyCount[];
  /** Session the close belongs to, captured at enqueue time so replays hit
   *  the right register session instead of whatever happens to be open. */
  sessionId?: number;
}

/** What the cashier typed for one of the drawer's other currencies. */
export interface CurrencyCountInput {
  currency: string;
  /** Decimals the currency takes: 2 for LBP, 3 for KWD. */
  minorUnits: number;
  input: string;
}

interface BuildCloseSessionPayloadParams {
  expected: number;
  actualInput: string;
  counts?: CurrencyCountInput[];
}

interface CloseSessionWithFallbackParams {
  payload: SessionClosePayload;
  closeSession: (payload: CloseSessionRequest, businessId: string) => Promise<CloseSessionResponse>;
  isFormMounted?: () => boolean;
  resolveSessionId?: (origin: string, locationId: number | null) => Promise<number | null>;
}

type CloseSessionResult = { status: "online" } | { status: "queued" };

function nonNegativeNumber(value: number): number {
  if (!Number.isFinite(value) || value < 0) return 0;
  return value;
}

export function positiveInteger(value: unknown): number | undefined {
  const numeric =
    typeof value === "string" ? Number(value.trim()) : Number(value);
  if (!Number.isInteger(numeric) || numeric <= 0) return undefined;
  return numeric;
}

export function buildCloseSessionPayload({
  expected,
  actualInput,
  counts = [],
}: BuildCloseSessionPayloadParams): SessionClosePayload {
  const actual = Number(actualInput);
  if (!Number.isFinite(actual) || actual < 0) {
    throw new InvalidCountedCashError();
  }

  const normalizedExpected = nonNegativeNumber(expected);
  const payload: SessionClosePayload = {
    closingFloat: actual,
    expected: normalizedExpected,
    variance: actual - normalizedExpected,
  };
  const counted = buildCurrencyCounts(counts);
  if (counted.length > 0) payload.counts = counted;
  return payload;
}

/**
 * The other currencies the cashier counted. A blank one was not counted and
 * is left out, so the server records it as not counted rather than as zero.
 */
export function buildCurrencyCounts(counts: CurrencyCountInput[]): CurrencyCount[] {
  const result: CurrencyCount[] = [];
  for (const count of counts) {
    const raw = count.input.trim();
    if (!raw) continue;
    const value = Number(raw);
    if (!Number.isFinite(value) || value < 0 || typedDecimals(raw) > count.minorUnits) {
      throw new InvalidCountedCashError();
    }
    result.push({ currency: count.currency, counted: value });
  }
  return result;
}

export class InvalidCountedCashError extends Error {
  constructor() {
    super("Enter a valid counted cash amount.");
    this.name = "InvalidCountedCashError";
  }
}

export class NoOpenRegisterSessionError extends Error {
  constructor() {
    super("No open register session found.");
    this.name = "NoOpenRegisterSessionError";
  }
}

export function isCloseAccessError(error: unknown): error is ApiError {
  return error instanceof ApiError && [401, 403, 404, 409].includes(error.statusCode);
}

export class CloseIdentityError extends TranslatableError {
  constructor(readonly cause?: ApiError) {
    super("Could not verify the drawer identity", "closeSession.closeError");
  }

  get statusCode() {
    return this.cause?.statusCode;
  }
}

export class InvalidCurrentSessionError extends TranslatableError {
  constructor() {
    super("Invalid current session response", "closeSession.closeError");
  }
}

function drawerId(value: unknown): number {
  const id = typeof value === "string" ? positiveInteger(value) : undefined;
  if (id === undefined || !Number.isSafeInteger(id) || value !== String(id)) {
    throw new InvalidCurrentSessionError();
  }
  return id;
}

/** Only an explicit absence is empty. Discovery never changes the active drawer. */
export async function readCurrentSession() {
  const response = await sessionClient.getCurrentSession({});
  if (response?.hasOpenSession === false && response.session === undefined) return null;
  if (response?.hasOpenSession !== true || !response.session) throw new InvalidCurrentSessionError();
  const { id, locationId } = response.session;
  return {
    id: drawerId(id),
    locationId: locationId === undefined ? null : drawerId(locationId),
  };
}

export async function resolveCloseSessionId(origin: string, locationId: number | null): Promise<number | null> {
  const active = useRegisterSessionStore.getState().activeSession;
  try {
    const session = await readCurrentSession();
    if (origin !== closeIdentity() || active !== useRegisterSessionStore.getState().activeSession) {
      throw new CloseIdentityError();
    }
    if (!session) {
      invalidateDrawer(origin, active);
      return null;
    }
    if (session.id !== active?.id || session.locationId !== locationId) throw new CloseIdentityError();
    return session.id;
  } catch (error) {
    const status = error && typeof error === "object" && "statusCode" in error ? error.statusCode : null;
    if (error instanceof CloseIdentityError || error instanceof InvalidCurrentSessionError ||
        (typeof status === "number" && [401, 403, 404, 409].includes(status))) {
      invalidateDrawer(origin, active);
    }
    throw error;
  }
}

export function lostDrawerConnection(error: unknown): boolean {
  return error instanceof Error && !("statusCode" in error) &&
    (error.name === "TimeoutError" || readsAsLostConnection(error.message));
}

/** A recent row can confirm a read, but absence from this page proves nothing. */
export async function resolveViewedSessionId(): Promise<number> {
  const owner = drawerOwner();
  if (!owner) throw new CloseIdentityError();
  const origin = closeIdentity();
  const stop = subscribeCloseIdentity();
  try {
    const { sessions } = await sessionClient.listSessions({});
    const own = sessions?.filter(row => row.status === "open" && row.staffId === owner.accountId);
    if (origin !== closeIdentity() || !drawerOwner() || own?.length !== 1) throw new CloseIdentityError();
    const { activeSession, status } = useRegisterSessionStore.getState();
    const id = drawerId(own[0].id);
    const location = own[0].locationId === undefined ? null : drawerId(own[0].locationId);
    if (location !== owner.locationId || (activeSession && activeSession.id !== id) || status === "none") {
      throw new CloseIdentityError();
    }
    return id;
  } finally {
    stop();
  }
}

// Transaction callers must never treat a refused verification as a dropped connection.
class DrawerVerificationError extends TranslatableError {
  readonly statusCode = 409;
  constructor() {
    super(getI18n().t("daySummary.loadError"), "daySummary.loadError");
  }
}

export async function resolveOpenSessionId(): Promise<number> {
  const active = useRegisterSessionStore.getState().activeSession;
  const id = trustedSessionId();
  const owner = drawerOwner();
  if (!id || !owner || hasUnresolvedClose(id)) throw new DrawerVerificationError();
  const origin = closeIdentity();
  const stop = subscribeCloseIdentity();
  try {
    let verified: number | null;
    try {
      verified = await resolveCloseSessionId(origin, owner.locationId);
    } catch (error) {
      if (!lostDrawerConnection(error) || !active?.scope || !canUseOffline(active.scope)) {
        throw new DrawerVerificationError();
      }
      verified = id;
    }
    if (active !== useRegisterSessionStore.getState().activeSession ||
        origin !== closeIdentity() || verified !== id || trustedSessionId() !== id || hasUnresolvedClose(id)) {
      throw new DrawerVerificationError();
    }
    return id;
  } finally {
    stop();
  }
}

/** The request a close sends, online or later from the queue. */
export function closeSessionRequest(sessionId: number, payload: SessionClosePayload): CloseSessionRequest {
  const request: CloseSessionRequest = { id: String(sessionId), closingFloat: payload.closingFloat };
  if (payload.counts && payload.counts.length > 0) {
    request.counts = payload.counts.map((count) => ({ currency: count.currency, counted: count.counted }));
  }
  return request;
}

/** Before discovery only a scoped close identifies the device that submitted it. */
export function hasUnresolvedClose(
  sessionId: number | null,
  queue = useSessionCloseQueueStore.getState().latest(),
): boolean {
  const business = resolveTenantBusinessId();
  const account = useUserStore.getState().userId;
  if (!business || !account || !hasCloseAccount()) return false;
  return queue.some((entry) => {
    if (entry.businessId && entry.businessId !== business) return false;
    if (sessionId === null) {
      return entry.scope?.businessId === business && entry.scope.accountId === account;
    }
    return [entry.sessionId, entry.payload.sessionId, entry.scope?.sessionId].some(
      (id) => id != null && String(id) === String(sessionId)
    );
  });
}

export async function closeSessionWithFallback({
  payload,
  closeSession,
  isFormMounted,
  resolveSessionId = resolveCloseSessionId,
}: CloseSessionWithFallbackParams): Promise<CloseSessionResult> {
  const operator = activeCloseScope();
  const sessionId = useRegisterSessionStore.getState().activeSession?.id;
  const businessId = resolveTenantBusinessId();
  const accountId = useUserStore.getState().userId;
  if (!sessionId || !businessId || !accountId || (!operator && !canCloseWithoutOperator())) {
    throw new CloseIdentityError();
  }
  const store = useSessionCloseQueueStore.getState();
  if (hasUnresolvedClose(sessionId)) {
    throw new TranslatableError('A close is already outstanding', 'closeSession.closeError');
  }
  const origin = closeIdentity();
  const money = pendingMoneyAtClose(sessionId);
  const stop = subscribeCloseIdentity();
  try {
    return await submitInCloseTurn(async (): Promise<CloseSessionResult> => {
      if (!hasTurn() || origin !== closeIdentity()) throw new CloseIdentityError();
      const verified = await withinLimit(resolveSessionId(origin, operator?.locationId ?? null))
        .catch((error: unknown) => {
          if (isCloseAccessError(error)) throw new CloseIdentityError(error);
          throw error;
        });
      // Only the matching server session with no location permits a device-only close.
      const scope: CloseScope = operator ?? {
        kind: 'device', accountId, sessionId, businessId,
        userId: null, posUserId: null, locationId: null, terminalId: null,
      };
      const current = () => origin === closeIdentity() && canRetryClose(scope);
      if (!current() || isFormMounted?.() === false) throw new CloseIdentityError();
      if (verified === null) throw new NoOpenRegisterSessionError();
      if (verified !== sessionId) throw new CloseIdentityError();
      if (!hasTurn() || pendingMoneyAtClose(sessionId) !== money) {
        throw new TranslatableError('Pending entries changed', 'closeSession.figuresChanged');
      }
      if (hasUnresolvedClose(sessionId)) {
        throw new TranslatableError('A close is already outstanding', 'closeSession.closeError');
      }
      const entry = store.reserve(payload, scope);
      if (!entry) throw new TranslatableError('Could not reserve the close', 'closeSession.closeError');
      forgetDrawer(scope);
      const request = closeSessionRequest(sessionId, entry.payload);
      const sameAttempt = () => resolveTenantBusinessId() === businessId &&
        store.latest().some((row) => sameQueuedClose(row, entry) && row.retries === entry.retries);
      const submit = async () => {
        const response = await closeSession(request, businessId).catch((error: unknown) => {
          // A refusal may arrive after the cashier has left. Preserve that count
          // for review, without scheduling an automatic resend.
          if (!isRetryableTransportError(error) && sameAttempt()) {
            store.markFailed(entry.id, 'Close refused');
          }
          throw error;
        });
        // The receipt belongs to the original operator even after navigation.
        return store.recordReceipt({
          id: entry.id, scope, countedAt: entry.queuedAt, kind: receiptKind(request, response),
        }, entry);
      };
      let accepted = false;
      try {
        accepted = await withinLimit(submit());
      } catch (error) {
        if (!current()) throw new CloseIdentityError();
        if (!isRetryableTransportError(error)) {
          // Only the original waiting caller can return to the editable count.
          if (isFormMounted?.() && sameAttempt()) store.markSynced(entry.id);
          throw error;
        }
      }
      if (!current()) throw new CloseIdentityError();
      if (accepted) return { status: "online" };
      if (!sameAttempt()) throw new CloseIdentityError();
      store.requeueStalled(entry.id);
      return { status: "queued" };
    });
  } finally {
    stop();
  }
}
