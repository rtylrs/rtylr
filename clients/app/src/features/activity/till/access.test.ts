import { describe, expect, it } from 'vitest';
import type { EffectiveAccess } from '@voxire/permissions';
import { createEffectiveAccess } from '../../../../test/effectiveAccess';
import type { StoredUser } from '../../../shared/stores/userStore';
import { canAccessPortalPath } from '../../../shared/utils/canAccessPortalPath';
import { historyLocations } from './access';

const VIEW = 'pos:history:view' as const;

function reader(scopes?: { scopeType: string; scopeId: string }[]): EffectiveAccess {
  const access = createEffectiveAccess('pos', { permissions: [VIEW] });
  if (scopes)
    access.apps[0].permissionScopes[VIEW] =
      scopes as EffectiveAccess['apps'][number]['permissionScopes'][typeof VIEW];
  return access;
}
const opens = (access: EffectiveAccess): boolean =>
  canAccessPortalPath({ effectiveAccess: access } as StoredUser, '/audit/till');

describe('who may read the till History in the Portal', () => {
  it('gives owners, admins and business wide readers every location', () => {
    for (const access of [
      createEffectiveAccess('pos', { isOwner: true }),
      createEffectiveAccess('pos', { isAdmin: true }),
      reader(),
    ]) {
      expect(historyLocations(access)).toBe('all');
      expect(opens(access)).toBe(true);
    }
  });

  it('keeps a location manager to the granted locations, with no Dash permission needed', () => {
    const access = reader([
      { scopeType: 'pos_location', scopeId: '2' },
      { scopeType: 'erp_warehouse', scopeId: '9' },
    ]);
    expect(historyLocations(access)).toEqual(['2']);
    expect(opens(access)).toBe(true);
    // The other log keeps its own permission.
    expect(canAccessPortalPath({ effectiveAccess: access } as StoredUser, '/audit')).toBe(false);
  });

  it('refuses everybody else, also a cashier who sees their own lines on the till', () => {
    const noScopeKey = reader();
    delete noScopeKey.apps[0].permissionScopes[VIEW];
    for (const access of [
      createEffectiveAccess('pos'),
      createEffectiveAccess('pos', { permissions: ['pos:register:use'] }),
      createEffectiveAccess('pos', { dashPermissions: ['hub:audit:view'] }),
      reader([{ scopeType: 'erp_warehouse', scopeId: '9' }]),
      noScopeKey,
      // An owner whose business has no POS.
      createEffectiveAccess('crm', { isOwner: true }),
    ]) {
      expect(historyLocations(access)).toBeNull();
      expect(opens(access)).toBe(false);
    }
    expect(historyLocations(undefined)).toBeNull();
  });
});
