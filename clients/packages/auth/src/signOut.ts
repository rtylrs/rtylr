import {
  broadcastWorkspaceSessionChange,
  clearBusinessStorageOnSignOut,
} from '@voxire/api';
import { clearServerFlags, resolveAuthUrl } from '@voxire/config';
import { holdSession } from './browserSession';
import { useUserStore } from './store';
import type { AppId } from './types';

/**
 * Clears the SSO token cookie (host + parent domain), broadcasts sign-out to
 * other tabs, clears all business-scoped browser storage, resets the shared
 * user store, and redirects to auth with ?redirect= so the next person on this
 * browser starts clean.
 *
 * `resolveAuthUrl()` returns the hosted sign-in application URL.
 */
export function signOut(appId: AppId): void {
  holdSession().revoke();
  clearServerFlags();
  clearBusinessStorageOnSignOut();
  broadcastWorkspaceSessionChange('signed_out');
  useUserStore.getState().logout();
  const u = new URL(resolveAuthUrl());
  u.searchParams.set('redirect', appId);
  window.location.href = u.toString();
}
