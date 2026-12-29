import { canEffectiveAccess, type EffectiveAccess } from '@voxire/permissions';

const HISTORY = 'pos:history:view';

/**
 * The locations whose History the person may read, `all` for the whole
 * business, or null when there is none. The API checks the same grants.
 */
export function historyLocations(
  access: EffectiveAccess | null | undefined
): 'all' | string[] | null {
  if (!access || !canEffectiveAccess(access, HISTORY, 'pos')) return null;
  if (access.isOwner || access.isAdmin) return 'all';
  const scopes = access.apps.find((app) => app.appId === 'pos')?.permissionScopes[HISTORY];
  if (!scopes) return null;
  if (scopes.length === 0) return 'all';
  const ids = scopes
    .filter((scope) => scope.scopeType === 'pos_location')
    .map((scope) => scope.scopeId);
  return ids.length > 0 ? ids : null;
}

export function canReadTillHistory(access: EffectiveAccess | null | undefined): boolean {
  return historyLocations(access) !== null;
}
