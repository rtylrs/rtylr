import {
  BUSINESS_ID_HEADER,
  createOneKitClient,
  readTokenFromCookie,
  readTokenUserId,
  resolveTenantBusinessId,
} from '@voxire/api';
import { UserServiceClient } from '@voxire/voxie/pos/user/v1/client';
import { posBusinessStorage } from '../storage/posTenantStorage';

/**
 * PIN sign-outs the server has not recorded yet. The till signs the person out
 * at once and never waits for this list: it is sent in the background, after an
 * offline spell too. The server records each sign-in's end once, so sending a
 * row again is safe.
 */

const userClient = createOneKitClient(UserServiceClient, 'pos');

const STORAGE_KEY = 'pos-sign-outs';
/** How long after it ended the server still takes a sign-in's token. */
const KEPT_MS = 7 * 24 * 60 * 60 * 1000;
/**
 * Answers that stay the same however often the row is sent. A 404 is not one:
 * it only comes from a server that does not have this route yet.
 */
const FINAL_REFUSALS = new Set([400, 422]);

interface SignOut {
  operatorToken: string;
  /** When the person signed out on this till (ISO 8601). */
  occurredAt: string;
}

interface TokenOwner {
  business: string;
  /** The account the till was signed in with. */
  device: string;
  expiresAt: number;
}

/** Whose sign-in the token is, read without checking it: the server does that. */
function ownerOf(token: string): TokenOwner | null {
  try {
    const payload = token.split('.')[1].replace(/-/g, '+').replace(/_/g, '/');
    const claims: unknown = JSON.parse(atob(payload));
    if (typeof claims !== 'object' || claims === null) return null;
    const { bid, did, exp } = claims as Record<string, unknown>;
    if (![bid, did, exp].every(Number.isSafeInteger)) return null;
    return { business: String(bid), device: String(did), expiresAt: Number(exp) * 1000 };
  } catch {
    return null;
  }
}

function isSignOut(value: unknown): value is SignOut {
  if (typeof value !== 'object' || value === null) return false;
  const row = value as Partial<Record<keyof SignOut, unknown>>;
  return typeof row.operatorToken === 'string' && typeof row.occurredAt === 'string';
}

function waiting(): SignOut[] {
  try {
    const stored: unknown = posBusinessStorage?.getItem(STORAGE_KEY);
    const rows = (stored as { state?: unknown } | null)?.state;
    return Array.isArray(rows) ? rows.filter(isSignOut) : [];
  } catch {
    // An unreadable list must never keep someone signed in.
    return [];
  }
}

function keep(rows: SignOut[]): void {
  if (rows.length === 0) posBusinessStorage?.removeItem(STORAGE_KEY);
  else posBusinessStorage?.setItem(STORAGE_KEY, { state: rows });
}

function forget(token: string): void {
  keep(waiting().filter((row) => row.operatorToken !== token));
}

/** Keeps the end of a PIN sign-in until the server has recorded it. */
export function queueSignOut(operatorToken: string | null | undefined): void {
  if (!operatorToken || !ownerOf(operatorToken)) return;
  const rows = waiting();
  if (rows.some((row) => row.operatorToken === operatorToken)) return;
  keep([...rows, { operatorToken, occurredAt: new Date().toISOString() }]);
}

function statusOf(error: unknown): number | null {
  if (!error || typeof error !== 'object' || !('statusCode' in error)) return null;
  return typeof error.statusCode === 'number' ? error.statusCode : null;
}

let sending: Promise<void> | null = null;

/**
 * Sends the sign-outs made under the account and business the till is signed in
 * with now. Another account's rows wait until it signs in here again.
 */
export function sendSignOuts(): Promise<void> {
  sending ??= sendEach().finally(() => {
    sending = null;
  });
  return sending;
}

async function sendEach(): Promise<void> {
  // Read again each time: someone may sign out while an earlier row is sent.
  const seen = new Set<string>();
  for (;;) {
    const row = waiting().find((each) => !seen.has(each.operatorToken));
    if (!row) return;
    seen.add(row.operatorToken);
    const owner = ownerOf(row.operatorToken);
    if (!owner || Date.now() > owner.expiresAt + KEPT_MS) {
      forget(row.operatorToken);
      continue;
    }
    const isOurs =
      owner.business === resolveTenantBusinessId() &&
      owner.device === readTokenUserId(readTokenFromCookie());
    if (!isOurs) continue;
    try {
      await userClient.pinSignOut(row, { headers: { [BUSINESS_ID_HEADER]: owner.business } });
    } catch (error) {
      if (!FINAL_REFUSALS.has(statusOf(error) ?? 0)) return;
    }
    forget(row.operatorToken);
  }
}
