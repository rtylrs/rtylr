import { readTokenUserId } from '@voxire/api';
import { useEmployeeSessionStore } from '../../stores/employeeSessionStore';
import { useUserStore } from '../../stores/userStore';

/**
 * The stored PIN sign-in belongs to the account this till was signed in with.
 * Call it once the stores are read: when another account signed in to the
 * browser since, the next person enters their own PIN.
 */
export function endPreviousPersonSession(token: string | null): void {
  const person = readTokenUserId(token);
  const { userId: previous } = useUserStore.getState();
  if (!person || !previous || person === previous) return;
  useEmployeeSessionStore.getState().endSession();
  useUserStore.setState({ userId: person });
}
