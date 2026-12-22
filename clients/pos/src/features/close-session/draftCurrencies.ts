import { getTenantKey, readTenantItem, removeTenantItem, writeTenantItem } from '@voxire/api';
import { sameCloseOperator, type CloseScope } from './closeIdentity';
import { InvalidCountedCashError } from './closeSessionWorkflow';
import { countCurrency, type CountCurrency } from './sessionCount';

const CURRENCIES = 'pos-drawer-count-currencies';

export function draftScopeParts(scope: CloseScope) {
  const { accountId, sessionId, userId, posUserId, terminalId, locationId } = scope;
  return scope.kind === 'device'
    ? [accountId, sessionId, 'device']
    : [accountId, sessionId, 'pin', userId, posUserId, terminalId, locationId];
}

export function checkedCurrencies(items: unknown): CountCurrency[] {
  if (!Array.isArray(items) || !items.length) throw new InvalidCountedCashError();
  const seen = new Set<string>();
  return items.map(item => {
    const code = countCurrency(item);
    if (!code || seen.has(code.currency)) throw new InvalidCountedCashError();
    seen.add(code.currency);
    return code;
  });
}

const options = (scope: CloseScope) => ({
  expectedBusinessId: scope.businessId,
  getScopeParts: () => draftScopeParts(scope),
});

export function currencyKey(scope: CloseScope) {
  return getTenantKey(CURRENCIES, draftScopeParts(scope), scope.businessId);
}

export function offlineCurrencies(scope: CloseScope) {
  const raw = readTenantItem(CURRENCIES, options(scope));
  return raw ? checkedCurrencies(JSON.parse(raw)) : null;
}

// Losing the right to count revokes offline restore, even during a final confirmation.
export function forgetCountCurrencies(scope: CloseScope) {
  if (sameCloseOperator(scope)) removeTenantItem(CURRENCIES, options(scope));
}

export function cacheCountCurrencies(scope: CloseScope, codes: CountCurrency[]) {
  const data = JSON.stringify(checkedCurrencies(codes));
  const storage = options(scope);
  writeTenantItem(CURRENCIES, data, storage);
  if (readTenantItem(CURRENCIES, storage) !== data) forgetCountCurrencies(scope);
}
