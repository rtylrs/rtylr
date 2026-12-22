import { getTenantKey, readTenantItem, removeTenantItem, writeTenantItem } from '@voxire/api';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { submitInCloseTurn } from '../offline-queue/sendQueues';
import { ownsSendTurn } from '../offline-queue/tabTurn';
import { canUseOffline } from '../open-session/drawerAccess';
import { closeIdentity, sameCloseOperator, subscribeCloseIdentity, trustedSessionId, type CloseScope } from './closeIdentity';
import {
  buildCloseSessionPayload,
  CloseIdentityError,
  closeSessionWithFallback,
  hasUnresolvedClose,
  InvalidCountedCashError,
  type CurrencyCountInput,
} from './closeSessionWorkflow';
import { countKey, readCloseFigures, type PreparedClose } from './prepareClose';
import { cacheCountCurrencies, checkedCurrencies, currencyKey, draftScopeParts, offlineCurrencies } from './draftCurrencies';
import type { CountCurrency } from './sessionCount';

// Drafts never enter the retry queue. Only the cashier can promote one to a submission.
const DRAFT = 'pos-unsent-drawer-count';

export interface CloseDraft {
  revision: string;
  counts: CurrencyCountInput[];
}

const draftStorage = (scope: CloseScope) => ({
  expectedBusinessId: scope.businessId,
  getScopeParts: () => draftScopeParts(scope),
  onUnavailable: (): never => { throw new CloseIdentityError(); },
});

// A failed read must not be treated as permission to replace an absent draft.
function readRaw(scope: CloseScope) {
  return readTenantItem(DRAFT, draftStorage(scope));
}

function writeDraft(scope: CloseScope, raw: string) {
  writeTenantItem(DRAFT, raw, draftStorage(scope));
  return readRaw(scope) === raw;
}

function currentDrawer(scope: CloseScope) {
  return (
    trustedSessionId() === scope.sessionId && sameCloseOperator(scope) && !hasUnresolvedClose(scope.sessionId)
  );
}

function available(scope: CloseScope, verified?: DraftContext) {
  return currentDrawer(scope) &&
    (canUseOffline(scope) || (verified?.scope === scope && verified.onlineAccess()));
}

function payload([base, ...counts]: CurrencyCountInput[]) {
  if (!base) throw new InvalidCountedCashError();
  return buildCloseSessionPayload({ actualInput: base.input, minorUnits: base.minorUnits, counts });
}

function checkedCounts(items: unknown): CurrencyCountInput[] {
  if (!Array.isArray(items)) throw new InvalidCountedCashError();
  const counts = checkedCurrencies(items).map((code, i) => {
    const input: unknown = items[i].input;
    if (typeof input !== 'string') throw new InvalidCountedCashError();
    return { ...code, input };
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
  isCurrent: () => boolean = () => true,
  verified?: DraftContext,
) {
  const origin = closeIdentity();
  const counts = checkedCounts(inputs);
  const stop = subscribeCloseIdentity();
  try {
    return await submitInCloseTurn(async () => {
      if (
        !isCurrent() ||
        !ownsSendTurn() ||
        origin !== closeIdentity() ||
        !available(scope, verified) ||
        (storedDraft(scope)?.revision ?? null) !== previous ||
        !available(scope, verified)
      )
        throw new CloseIdentityError();
      const draft = { revision: crypto.randomUUID(), counts };
      const raw = JSON.stringify(draft);
      if (!writeDraft(scope, raw)) throw new CloseIdentityError();
      return draft;
    });
  } finally {
    stop();
  }
}

/** The returned confirmation applies once, to exactly the count displayed after the drain. */
export async function reviewCloseDraft(scope: CloseScope, draft: CloseDraft, verified?: DraftContext) {
  const origin = closeIdentity();
  const { cashRevision, activeSession } = useRegisterSessionStore.getState();
  const raw = JSON.stringify(draft);
  const counts = checkedCounts(draft.counts);
  const sameForm = () =>
    origin === closeIdentity() &&
    activeSession === useRegisterSessionStore.getState().activeSession &&
    cashRevision === useRegisterSessionStore.getState().cashRevision;
  const current = () => sameForm() && readRaw(scope) === raw;
  if (!available(scope, verified) || !current()) throw new CloseIdentityError();
  const figures = await readCloseFigures();
  const { count, money } = figures;
  if (!available(scope, verified) || !current() || count.kind === 'blocked' || figures.unsent || money !== '[]') {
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
    movement: figures.movement,
    async confirm(isFormMounted: () => boolean) {
      if (confirmed || !isFormMounted() || !current() || !available(scope, verified)) throw new CloseIdentityError();
      confirmed = true;
      return closeSessionWithFallback({
        payload: request,
        isFormMounted: () =>
          cashRevision === useRegisterSessionStore.getState().cashRevision && isFormMounted(),
        verifyCount: async () => {
          if (!current() || !available(scope, verified)) return false;
          const final = await readCloseFigures(false);
          return (
            current() &&
            available(scope, verified) &&
            final.count.kind !== 'blocked' &&
            figures.movement === final.movement &&
            money === final.money &&
            !final.unsent &&
            snapshot === countKey(final.count)
          );
        },
        restoreRefusedDraft: () => {
          try {
            if (!ownsSendTurn() || !sameForm() || !sameCloseOperator(scope) || readRaw(scope) !== null) return false;
            return writeDraft(scope, raw);
          } catch {
            // Preserve the failed reservation if the exact draft cannot be restored.
            return false;
          }
        },
        retireDraft: () => {
          try {
            if (!ownsSendTurn() || !current()) return false;
            removeTenantItem(DRAFT, draftStorage(scope));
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

export interface DraftContext {
  scope: CloseScope;
  draft: CloseDraft | null;
  currencies: CountCurrency[];
  offline: boolean;
  onlineAccess: () => boolean;
  changed: boolean;
}

export function readDraftContext(count: PreparedClose['count']): DraftContext | null {
  const scope = useRegisterSessionStore.getState().activeSession?.scope;
  if (!scope || !currentDrawer(scope)) return null;
  if (count.kind === 'blocked' && !canUseOffline(scope)) return null;
  if (count.kind === 'blocked' && count.reason !== 'offline') return null;
  const currencies = count.kind === 'blocked' ? offlineCurrencies(scope)
    : checkedCurrencies([count.baseCurrency, ...count.otherCurrencies]);
  if (!currencies) return null;
  if (count.kind !== 'blocked') cacheCountCurrencies(scope, currencies);
  // A first validation refusal retired the offline proof. A new server read
  // authorizes editing this form only, without granting offline access again.
  const origin = closeIdentity();
  const { activeSession, cashRevision } = useRegisterSessionStore.getState();
  const online = count.kind !== 'blocked' && !canUseOffline(scope);
  const draft = storedDraft(scope);
  const saved = draft && checkedCurrencies(draft.counts);
  return {
    scope, draft, currencies, offline: count.kind === 'blocked',
    onlineAccess: () => online && origin === closeIdentity() &&
      activeSession === useRegisterSessionStore.getState().activeSession &&
      cashRevision === useRegisterSessionStore.getState().cashRevision,
    changed: !!saved && JSON.stringify(saved) !== JSON.stringify(currencies),
  };
}

export function canCloseWithoutDraft(scope?: CloseScope) {
  if (!scope) return true;
  try {
    return currentDrawer(scope) && readRaw(scope) === null;
  } catch {
    return false;
  }
}

export function observeDraft(scope: CloseScope, changed: () => void) {
  const name = getTenantKey(DRAFT, draftScopeParts(scope), scope.businessId);
  const metadata = currencyKey(scope);
  const refresh = (event: StorageEvent) => {
    if (!event.key || event.key === name || event.key === metadata) changed();
  };
  window.addEventListener('storage', refresh);
  return () => window.removeEventListener('storage', refresh);
}
