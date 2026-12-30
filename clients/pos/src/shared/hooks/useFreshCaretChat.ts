import { useLayoutEffect } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { syncCaretAccess, useChatsStore } from '@voxire/caret';
import { useEmployeeSessionStore } from '../stores/employeeSessionStore';
import { useUserStore } from '../stores/userStore';
import { usePosQueryScope } from './usePosQueryScope';

// The first check after loading always starts fresh.
syncCaretAccess('');

/**
 * Starts a fresh Caret chat for each person on the till: at every PIN sign-in,
 * when a session ends, and when the business, account or location changes.
 * Used in the app shell, so it also runs on the PIN screen.
 */
export function useFreshCaretChat(): void {
  const queryClient = useQueryClient();
  const { businessId, locationId } = usePosQueryScope();
  const accountId = useUserStore((s) => s.userId);
  const personId = useEmployeeSessionStore((s) => (s.isActive ? s.employee?.id : null));
  const scope = JSON.stringify([businessId, accountId, locationId, personId ?? null]);

  useLayoutEffect(() => {
    if (!syncCaretAccess(scope)) return;
    useChatsStore.getState().clear();
    queryClient.removeQueries({ queryKey: ['caret'] });
  }, [scope, queryClient]);
}
