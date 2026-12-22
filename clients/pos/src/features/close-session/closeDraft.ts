import { getTenantKey } from '@voxire/api';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { submitInCloseTurn } from '../offline-queue/sendQueues';
import { ownsSendTurn } from '../offline-queue/tabTurn';
import { canUseOffline } from '../open-session/drawerAccess';
import { closeIdentity, subscribeCloseIdentity, trustedSessionId, type CloseScope } from './closeIdentity';
import {
  buildCloseSessionPayload,
  CloseIdentityError,
  closeSessionWithFallback,
  hasUnresolvedClose,
  InvalidCountedCashError,
  type CurrencyCountInput,
} from './closeSessionWorkflow';
import { countKey, readCloseFigures } from './prepareClose';
import { countCurrency } from './sessionCount';

// Drafts never enter the retry queue. Only the cashier can promote one to a submission.
const DRAFT = 'pos-unsent-drawer-count';

export interface CloseDraft {
  revision: string;
  counts: CurrencyCountInput[];
}

function key(scope: CloseScope) {
  const { accountId, sessionId, userId, posUserId, terminalId, locationId } = scope;
  const parts = scope.kind === 'device'
    ? [accountId, sessionId, 'device']
    : [accountId, sessionId, 'pin', userId, posUserId, terminalId, locationId];
  const name = getTenantKey(DRAFT, parts);
  if (!name) throw new CloseIdentityError();
  return name;
}

// A failed read must not be treated as permission to replace an absent draft.
function readRaw(scope: CloseScope) {
  return window.localStorage.getItem(key(scope));
}

function available(scope: CloseScope) {
  return (
    trustedSessionId() === scope.sessionId && canUseOffline(scope) && !hasUnresolvedClose(scope.sessionId)
  );
}

function payload([base, ...counts]: CurrencyCountInput[]) {
  if (!base) throw new InvalidCountedCashError();
  return buildCloseSessionPayload({ actualInput: base.input, minorUnits: base.minorUnits, counts });
}

function checkedCounts(items: unknown): CurrencyCountInput[] {
  if (!Array.isArray(items)) throw new InvalidCountedCashError();
  const seen = new Set<string>();
  const counts = items.map((item) => {
    const code = countCurrency(item);
    if (!code || seen.has(code.currency) || typeof item.input !== 'string')
      throw new InvalidCountedCashError();
    seen.add(code.currency);
    return { ...code, input: item.input };
  });
  payload(counts);
  return counts;
}

export function readCloseDraft(scope: CloseScope): CloseDraft | null {
  return available(scope) ? storedDraft(scope) : null;
}

function storedDraft(scope: CloseScope): CloseDraft | null {
  const raw = readRaw(scope);
  if (raw === null) return null;
  const row: unknown = JSON.parse(raw);
  if (
    !row ||
    typeof row !== 'object' ||
    !('revision' in row) ||
    typeof row.revision !== 'string' ||
    !row.revision ||
    !('counts' in row)
  ) {
    throw new InvalidCountedCashError();
  }
  return { revision: row.revision, counts: checkedCounts(row.counts) };
}

export async function saveCloseDraft(
  scope: CloseScope,
  inputs: CurrencyCountInput[],
  previous: string | null,
) {
  const origin = closeIdentity();
  const counts = checkedCounts(inputs);
  const stop = subscribeCloseIdentity();
  try {
    return await submitInCloseTurn(async () => {
      if (
        !ownsSendTurn() ||
        origin !== closeIdentity() ||
        !available(scope) ||
        (storedDraft(scope)?.revision ?? null) !== previous ||
        !available(scope)
      )
        throw new CloseIdentityError();
      const draft = { revision: crypto.randomUUID(), counts };
      const raw = JSON.stringify(draft);
      window.localStorage.setItem(key(scope), raw);
      if (readRaw(scope) !== raw) throw new CloseIdentityError();
      return draft;
    });
  } finally {
    stop();
  }
}

/** The returned confirmation applies once, to exactly the count displayed after the drain. */
export async function reviewCloseDraft(scope: CloseScope, draft: CloseDraft) {
  const origin = closeIdentity();
  const { cashRevision, activeSession } = useRegisterSessionStore.getState();
  const raw = JSON.stringify(draft);
  const counts = checkedCounts(draft.counts);
  const current = () =>
    origin === closeIdentity() &&
    activeSession === useRegisterSessionStore.getState().activeSession &&
    cashRevision === useRegisterSessionStore.getState().cashRevision &&
    readRaw(scope) === raw;
  if (!available(scope) || !current()) throw new CloseIdentityError();
  const figures = await readCloseFigures();
  const { count, money } = figures;
  if (!available(scope) || !current() || count.kind === 'blocked' || figures.unsent || money !== '[]') {
    throw new CloseIdentityError();
  }
  const codes = [count.baseCurrency, ...count.otherCurrencies];
  if (
    codes.length !== counts.length ||
    codes.some(
      ({ currency, minorUnits }, index) =>
        currency !== counts[index].currency || minorUnits !== counts[index].minorUnits,
    )
  ) {
    throw new InvalidCountedCashError();
  }
  const snapshot = countKey(count);
  const request = payload(counts);
  let confirmed = false;
  return {
    count,
    counts,
    async confirm(isFormMounted: () => boolean) {
      if (confirmed || !isFormMounted() || !current() || !available(scope)) throw new CloseIdentityError();
      confirmed = true;
      return closeSessionWithFallback({
        payload: request,
        isFormMounted: () =>
          cashRevision === useRegisterSessionStore.getState().cashRevision && isFormMounted(),
        verifyCount: async () => {
          if (!current() || !available(scope)) return false;
          const final = await readCloseFigures(false);
          return (
            current() &&
            available(scope) &&
            final.count.kind !== 'blocked' &&
            figures.movement === final.movement &&
            money === final.money &&
            !final.unsent &&
            snapshot === countKey(final.count)
          );
        },
        retireDraft: () => {
          try {
            if (!ownsSendTurn() || !current()) return false;
            window.localStorage.removeItem(key(scope));
            return true;
          } catch {
            // No request was dispatched. Release the reservation and leave the draft for review.
            return false;
          }
        },
      });
    },
  };
}
