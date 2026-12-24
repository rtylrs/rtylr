import { readTenantItem, removeTenantItem, writeTenantItem } from '@voxire/api';
import { reportWaitsForTab } from '../../shared/stores/queueWarningStore';

/**
 * Two open tabs of one till share its queues, and both would create the same
 * order. Only one tab at a time may therefore send.
 */

const NAME = 'rtylr-pos-sending';

/**
 * How long a tab keeps its turn after its last send. The browser passes on a
 * write to the stored queue and a free turn separately, and the next tab must
 * not start from the queue as it was before.
 */
const SETTLE_MS = 250;

/** After this long the cashier is told that another tab holds the turn. */
const LONG_WAIT_MS = 3 * 60_000;

let keepsTurn = (): boolean => true;

/**
 * False once another tab has taken the turn from this one, which only happens
 * without the browser's lock. Ask before each send, and then send nothing more.
 */
export const hasTurn = (): boolean => keepsTurn();

/** Waits for the turn, and tells the cashier when that takes long. */
async function waitFor<T>(turn: Promise<T>): Promise<T> {
  const long = setTimeout(() => reportWaitsForTab(true), LONG_WAIT_MS);
  try {
    return await turn;
  } finally {
    clearTimeout(long);
    reportWaitsForTab(false);
  }
}

interface Turn {
  giveUp: () => void;
  ending?: ReturnType<typeof setTimeout>;
}

let held: Turn | null = null;

/** A lease alone cannot prove that another tab did not submit concurrently. */
export const hasBrowserTurn = (): boolean => held !== null;

// Existing drains can still recover when lease storage is full. New writes cannot.
export const ownsSendTurn = () => held !== null || (keepsTurn === holdsLease && holdsLease());

/**
 * Runs `send` once no other tab is sending. A tab that closes or crashes gives
 * its turn up. Call it for one send of this tab at a time.
 */
export async function inTurn<T>(send: () => Promise<T>): Promise<T> {
  const turn = held ?? (await waitFor(browserTurn()));
  if (!turn) return underLease(send);
  held = turn;
  clearTimeout(turn.ending);
  try {
    return await send();
  } finally {
    turn.ending = setTimeout(() => {
      held = null;
      turn.giveUp();
    }, SETTLE_MS);
  }
}

/** The browser's own lock, or null where it has none or refuses it. */
async function browserTurn(): Promise<Turn | null> {
  if (typeof navigator === 'undefined' || !navigator.locks) return null;
  try {
    return await new Promise<Turn>((resolve, reject) => {
      const whenGivenUp = (): Promise<void> => new Promise((giveUp) => resolve({ giveUp }));
      navigator.locks.request(NAME, whenGivenUp).catch(reject);
    });
  } catch {
    return null;
  }
}

/**
 * Without the browser's lock, a tab writes down that it is sending and until
 * when, and renews that while it sends. The limits: a tab that crashes holds
 * the turn until its time is over, a tab that is suspended for longer than
 * that loses it and stops after the entry it was sending, two tabs that write
 * at the same moment are only told apart if the browser shows both writes
 * within SETTLE_MS, and a storage without room for the turn has none.
 */
const STORED_AS = 'pos-sending';
const LEASE_MS = 3 * 60_000;
const RENEW_MS = 15_000;
const ASK_AGAIN_MS = 1000;

const tab = `tab_${Math.random().toString(36).slice(2)}`;

interface Lease {
  tab: string;
  until: number;
}

const wait = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

function readLease(): Lease | null {
  try {
    const lease = JSON.parse(readTenantItem(STORED_AS) ?? 'null') as Lease | null;
    const left = (lease?.until ?? 0) - Date.now();
    // A time further away than a lease lasts is from before the clock was changed.
    return left > 0 && left <= LEASE_MS ? lease : null;
  } catch {
    return null;
  }
}

function writeLease(): void {
  writeTenantItem(STORED_AS, JSON.stringify({ tab, until: Date.now() + LEASE_MS }));
}

const holdsLease = (): boolean => readLease()?.tab === tab;

function giveUpLease(): void {
  if (holdsLease()) removeTenantItem(STORED_AS);
}

async function underLease<T>(send: () => Promise<T>): Promise<T> {
  // From the start: a tab closed right after it took the turn gives it back too.
  const onLeave = (event: PageTransitionEvent): void => {
    if (!event.persisted) giveUpLease();
  };
  window.addEventListener('pagehide', onLeave);
  let renewing: ReturnType<typeof setInterval> | undefined;
  try {
    if (await waitFor(takeLease())) {
      keepsTurn = holdsLease;
      // Never taken back: a tab that slept past its time finds another one sending.
      renewing = setInterval(() => holdsLease() && writeLease(), RENEW_MS);
    }
    return await send();
  } finally {
    clearInterval(renewing);
    keepsTurn = () => true;
    window.removeEventListener('pagehide', onLeave);
    giveUpLease();
  }
}

/** False when this browser does not store it. */
async function takeLease(): Promise<boolean> {
  for (;;) {
    const holder = readLease();
    if (holder && holder.tab !== tab) {
      await wait(ASK_AGAIN_MS);
      continue;
    }
    writeLease();
    if (!readLease()) return false;
    await wait(SETTLE_MS);
    if (holdsLease()) return true;
  }
}
