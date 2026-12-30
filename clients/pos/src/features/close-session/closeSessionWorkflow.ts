import { stagedCashBlocksClose } from "../../shared/stores/cashMovementQueueStore";
import { canUseOffline, forgetDrawer, invalidateDrawer } from "../open-session/drawerAccess";
import { createOneKitClient, resolveTenantBusinessId } from "@voxire/api";
import { ApiError, SessionServiceClient } from "@voxire/voxie/pos/session/v1/client";
import type { CloseSessionRequest } from "@voxire/voxie/pos/session/v1/types";
import { readsAsLostConnection, isRetryableTransportError, UnsendableEntryError } from "../../shared/utils/errorClassify";
import { typedDecimals } from "../../shared/utils/decimals";
import { useRegisterSessionStore } from "../../shared/stores/registerSessionStore";
import { useUserStore } from "../../shared/stores/userStore";
import { trustedSessionId, drawerOwner, hasCloseAccount, activeCloseScope, canCloseWithoutOperator, canRetryClose, closeIdentity, subscribeCloseIdentity } from "./closeIdentity";
import { submitBoundClose } from "./boundClose";
import { receiptKind } from "./closeCounts";
import { sameQueuedClose, useSessionCloseQueueStore } from "../../shared/stores/sessionCloseQueueStore";
import { pendingMoneyAtClose, submitInCloseTurn } from "../offline-queue/sendQueues";
import { ownsSendTurn } from "../offline-queue/tabTurn";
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
  expected?: number;
  variance?: number;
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
  expected?: number;
  actualInput: string;
  minorUnits?: number;
  counts?: CurrencyCountInput[];
}

interface CloseSessionWithFallbackParams {
  payload: SessionClosePayload;
  closeSession?: typeof submitBoundClose;
  isFormMounted?: () => boolean;
  verifyCount?: () => Promise<boolean>;
  retireDraft?: () => boolean;
  restoreRefusedDraft?: () => boolean;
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
  minorUnits = 3,
  counts = [],
}: BuildCloseSessionPayloadParams): SessionClosePayload {
  const actual = Number(actualInput);
  if (!actualInput.trim() || !Number.isFinite(actual) || actual < 0 || typedDecimals(actualInput) > minorUnits) {
    throw new InvalidCountedCashError();
  }

  const payload: SessionClosePayload = { closingFloat: actual };
  if (expected !== undefined) {
    payload.expected = nonNegativeNumber(expected);
    payload.variance = actual - payload.expected;
  }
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
  const { id, locationId, openedAt } = response.session;
  return {
    id: drawerId(id),
    locationId: locationId === undefined ? null : drawerId(locationId),
    openedAt: openedAt || undefined,
  };
}

// Discovery can verify the same drawer again while an older lookup is in flight.
let discoveryVersion = 0;
export function recordDrawerDiscovery() {
  discoveryVersion++;
}

export async function resolveCloseSessionId(origin: string, locationId: number | null): Promise<number | null> {
  const active = useRegisterSessionStore.getState().activeSession;
  const version = discoveryVersion;
  try {
    const session = await readCurrentSession();
    if (version !== discoveryVersion) throw new CloseIdentityError();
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
    if (version !== discoveryVersion) throw new CloseIdentityError();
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
    super(
      "Could not verify this drawer. Check your connection and access, then try again.",
      "closeSession.verifyDrawer",
    );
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
  const { closingFloat, counts } = payload;
  if (!Number.isSafeInteger(sessionId) || sessionId < 1 ||
      (payload.sessionId !== undefined && payload.sessionId !== sessionId) ||
      !Number.isFinite(closingFloat) || closingFloat < 0 ||
      (counts !== undefined && (!Array.isArray(counts) || Array.from(counts).some((item) =>
        !item || typeof item.currency !== "string" || !item.currency.trim() ||
        !Number.isFinite(item.counted) || item.counted < 0
      )))) {
    throw new UnsendableEntryError("Invalid saved drawer count.");
  }
  const request: CloseSessionRequest = { id: String(sessionId), closingFloat };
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
  closeSession = submitBoundClose,
  isFormMounted,
  verifyCount,
  retireDraft,
  restoreRefusedDraft,
  resolveSessionId = resolveCloseSessionId,
}: CloseSessionWithFallbackParams): Promise<CloseSessionResult> {
  const operator = activeCloseScope();
  const active = useRegisterSessionStore.getState().activeSession;
  const sessionId = active?.id;
  const businessId = resolveTenantBusinessId();
  const accountId = useUserStore.getState().userId;
  if (!sessionId || !businessId || !accountId || (!operator && !canCloseWithoutOperator())) {
    throw new CloseIdentityError();
  }
  const original = structuredClone(payload);
  const request = closeSessionRequest(sessionId, original);
  const store = useSessionCloseQueueStore.getState();
  if (hasUnresolvedClose(sessionId)) {
    throw new TranslatableError('A close is already outstanding', 'closeSession.closeError');
  }
  const origin = closeIdentity();
  const money = pendingMoneyAtClose(sessionId);
  const stop = subscribeCloseIdentity();
  try {
    return await submitInCloseTurn(async (): Promise<CloseSessionResult> => {
      if (!ownsSendTurn() || origin !== closeIdentity()) throw new CloseIdentityError();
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
      const current = () => origin === closeIdentity() && canRetryClose(scope) &&
        active === useRegisterSessionStore.getState().activeSession;
      if (!current() || isFormMounted?.() === false) throw new CloseIdentityError();
      if (verified === null) throw new NoOpenRegisterSessionError();
      if (verified !== sessionId) throw new CloseIdentityError();
      if (verifyCount) {
        const valid = ownsSendTurn() && await withinLimit(verifyCount()).catch(() => false);
        if (!valid || !current() || isFormMounted?.() === false) throw new CloseIdentityError();
      }
      if (!ownsSendTurn() || pendingMoneyAtClose(sessionId) !== money) {
        throw new TranslatableError('Pending entries changed', 'closeSession.figuresChanged');
      }
      if (hasUnresolvedClose(sessionId)) {
        throw new TranslatableError('A close is already outstanding', 'closeSession.closeError');
      }
      if (stagedCashBlocksClose(businessId, sessionId)) throw new CloseIdentityError();
      const entry = store.reserve(original, scope);
      if (!entry) throw new TranslatableError('Could not reserve the close', 'closeSession.closeError');
      const sameAttempt = (syncing = false) => resolveTenantBusinessId() === businessId &&
        store.latest().some((row) => sameQueuedClose(row, entry) && row.retries === entry.retries &&
          (!syncing || row.status === 'syncing'));
      const submit = async () => {
        if (!ownsSendTurn() || !current() || !sameAttempt(true) || isFormMounted?.() === false ||
            stagedCashBlocksClose(businessId, sessionId) || retireDraft?.() === false) {
          if (sameAttempt(true)) store.markSynced(entry.id);
          throw new CloseIdentityError();
        }
        forgetDrawer(scope);
        const response = await closeSession(request, scope, "verified_current").catch((error: unknown) => {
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
        if (!isRetryableTransportError(error)) {
          if (!current()) throw new CloseIdentityError();
          // Only a definitive first validation failure can return to editing.
          if (error && typeof error === "object" && "statusCode" in error &&
              (error.statusCode === 400 || error.statusCode === 422) &&
              isFormMounted?.() && sameAttempt() && restoreRefusedDraft?.() !== false) {
            store.markSynced(entry.id);
          }
          throw error;
        }
      }
      if (!accepted && sameAttempt()) store.requeueStalled(entry.id);
      if (!current()) throw new CloseIdentityError();
      if (accepted) return { status: "online" };
      if (!sameAttempt()) throw new CloseIdentityError();
      return { status: "queued" };
    });
  } finally {
    stop();
  }
}
