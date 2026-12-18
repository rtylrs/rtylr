import {
  broadcastWorkspaceSessionChange,
  clearBusinessStorageOnSignOut,
  readTokenBusinessId,
  tokensHaveDifferentPerson,
} from '@voxire/api';
import {
  getCookie,
  getDefaultCookieDomain,
  removeCookie,
  setCookie,
  signOut,
  type AppId,
} from '@voxire/auth';
import { useCaretStore, useChatsStore } from '@voxire/caret';
import { queryClient } from '../lib/react-query';
import { useBusinessStore } from '../stores/businessStore';
import { useConfigStore } from '../stores/configStore';
import { useMenuStore } from '../stores/menuStore';
import { useUserStore } from '../stores/userStore';
import { useHRConfigStore } from '../../modules/hr/shared/stores/hrConfigStore';
import { useHRSetupStore } from '../../modules/hr/shared/stores/hrSetupStore';
import { useLeadFilters } from '../../modules/crm/features/sales/data/leadFilters';
import { disablePushBeforeSignOut } from '../notifications/push';

/**
 * Resets the React Query cache and every in-memory business-scoped store so no
 * state from the previous business survives a workspace switch or sign-out.
 */
export function resetPortalWorkspaceState(): void {
  queryClient.clear();
  useBusinessStore.getState().reset();
  useConfigStore.getState().reset();
  useMenuStore.setState({
    id: null,
    items: [],
    allMenus: [],
    activeMenuId: null,
    status: 'idle',
  });
  useHRConfigStore.getState().clearConfig();
  useHRSetupStore.getState().reset();
  useLeadFilters.getState().reset();
  const caret = useCaretStore.getState();
  for (const tab of caret.tabs.slice(1)) {
    caret.closeTab(tab.id);
  }
  caret.reset();
  useChatsStore.getState().clear();
  useUserStore.getState().logout();
}

export interface SwitchPortalWorkspaceOptions {
  /** Reload the page after switching (defaults to true). */
  reload?: boolean;
}

/**
 * Single Portal workspace-switch entry point used by the sidebar switcher,
 * Settings > Businesses, and onboarding. Clears query cache and stores before
 * replacing the token cookie, broadcasts the switch to other open tabs, and
 * reloads.
 *
 * Returns false, and only reloads, when the person who asked for the switch is
 * no longer the one signed in: their token must not replace someone else's.
 */
export function switchPortalWorkspace(
  token: string,
  options: SwitchPortalWorkspaceOptions = {}
): boolean {
  const { reload = true } = options;
  const currentToken = getCookie('token');
  if (!currentToken || tokensHaveDifferentPerson(currentToken, token)) {
    window.location.reload();
    return false;
  }
  const nextBusinessId = readTokenBusinessId(token);

  // Reset in-memory caches and stores BEFORE swapping the cookie so no reset
  // writes land under the destination business's storage key.
  resetPortalWorkspaceState();

  removeCookie('token', { domain: getDefaultCookieDomain() });
  removeCookie('token');
  setCookie('token', token, {
    days: 30,
    sameSite: 'lax',
    domain: getDefaultCookieDomain(),
  });

  broadcastWorkspaceSessionChange('business_switched', nextBusinessId);

  if (reload) {
    window.location.reload();
  }
  return true;
}

export interface SignOutPortalOptions {
  /** Unsubscribe browser web-push notifications before clearing credentials (defaults to true). */
  disablePush?: boolean;
}

/**
 * Single Portal sign-out entry point. Disables push, clears query cache and
 * every store, removes every non-device key from browser storage, notifies
 * other tabs, revokes/clears cookies, and redirects to SSO.
 */
export function signOutPortal(
  appId: AppId = 'dash',
  options: SignOutPortalOptions = {}
): Promise<void> {
  if (options.disablePush === false) {
    resetPortalWorkspaceState();
    clearBusinessStorageOnSignOut();
    signOut(appId);
    return Promise.resolve();
  }
  return (async () => {
    try {
      await disablePushBeforeSignOut();
    } catch {
      // Never block sign-out when push cleanup fails.
    }
    resetPortalWorkspaceState();
    clearBusinessStorageOnSignOut();
    signOut(appId);
  })();
}
