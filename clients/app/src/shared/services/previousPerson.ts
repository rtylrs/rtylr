import { clearBusinessStorageOnSignOut, readTokenUserId } from '@voxire/api';
import { dropPreviousPersonPush } from '../notifications/push';
import { useUserStore } from '../stores/userStore';

/**
 * True when this browser keeps the account of someone other than the person now
 * signed in. The sign-in pages are on another address and cannot clear what the
 * Portal stored, so it stays when one person signs in over another.
 */
export function keepsAnotherPerson(token: string): boolean {
  const keptId = useUserStore.getState().user?.id;
  const signedInId = readTokenUserId(token);
  return keptId != null && signedInId !== null && String(keptId) !== signedInId;
}

/**
 * Clears what only this tab keeps, such as filters and searches, when someone
 * else has signed in from another tab. What the tabs share may already be theirs.
 */
export function clearPreviousPersonTab(): void {
  window.sessionStorage.clear();
}

/**
 * Leaves nothing of the previous person in this browser: their pushes, their
 * stored work and, by reloading, everything still in memory.
 */
export async function forgetPreviousPerson(): Promise<void> {
  await dropPreviousPersonPush();
  useUserStore.setState({ user: null, isAuthenticated: false });
  clearBusinessStorageOnSignOut();
  window.location.reload();
}
