import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import {
  loadView,
  readCachedView,
  saveView,
  type AccountView,
  type ProjectView,
} from './projectViewSync';
import { removeOldViewKeys } from './removeOldViewKeys';

/**
 * One person's view of one project, kept on their account so it is the same on
 * every device. This browser's last copy shows at once and the account's value
 * replaces it when it arrives; opening or refocusing the view asks again.
 *
 * `load` turns what is stored (undefined when nothing is) into the preference,
 * so each view keeps its own validation and defaults. It must be stable. A
 * change is saved at once; one that returns the current value saves nothing.
 *
 * The third value is false only while the account's value is on its way and
 * this browser has no copy: wait for it rather than draw a layout that is about
 * to change. Before the user is known the defaults stand and nothing is saved.
 */
export function useUserProjectPref<T>(
  view: ProjectView,
  userId: string | null,
  projectId: string,
  load: (stored: unknown) => T
): [T, (change: (current: T) => T) => void, boolean] {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const scope = useMemo(
    () => (userId && projectId ? { view, userId, projectId } : null),
    [view, userId, projectId]
  );
  const queryKey = useMemo(
    () => ['project-view-settings', view, userId, projectId],
    [view, userId, projectId]
  );

  useEffect(removeOldViewKeys, []);

  const account = useQuery<AccountView>({
    queryKey,
    queryFn: () => loadView({ view, userId: userId ?? '', projectId }),
    enabled: scope !== null,
    staleTime: 0,
    refetchOnMount: 'always',
    refetchOnWindowFocus: 'always',
  });
  const cached = useMemo(() => (scope ? readCachedView(scope) : undefined), [scope]);
  const [changed, setChanged] = useState<{ queryKey: unknown; stored: AccountView }>();

  const visitorView = changed?.queryKey === queryKey ? changed.stored : undefined;
  const stored = scope ? (account.data ?? cached) : visitorView;
  const value = useMemo(() => load(stored?.value), [load, stored]);

  // Several changes in one event build on each other, not on the value the
  // last render saw.
  const latest = useRef(value);
  latest.current = value;
  const latestKey = useRef(queryKey);
  latestKey.current = queryKey;

  const update = useCallback(
    (change: (current: T) => T) => {
      const next = change(latest.current);
      if (Object.is(next, latest.current)) return;
      latest.current = next;
      const view = { value: next };
      const known =
        !scope || cached !== undefined || queryClient.getQueryData(queryKey) !== undefined;
      if (scope) queryClient.setQueryData<AccountView>(queryKey, view);
      // React Query tells its readers a tick later; this redraws with the event.
      setChanged({ queryKey, stored: view });
      if (!scope) return;
      saveView(scope, {
        value: next,
        apply: (held) => change(load(held)),
        known,
        onFailed: () =>
          toast.error(t('flow.viewSettings.saveFailed'), { id: 'flow-view-settings' }),
        onCaughtUp: (value) => {
          queryClient.setQueryData<AccountView>(queryKey, { value });
          if (latestKey.current === queryKey) latest.current = load(value);
        },
      });
    },
    [scope, cached, load, queryKey, queryClient, t]
  );

  // Asking again after a failed load clears the error. A view that is already
  // drawn stays, rather than give way to a loading line on every refocus.
  const drawn = useRef<unknown>(null);
  if (stored !== undefined || scope === null || account.isError) drawn.current = queryKey;

  return [value, update, drawn.current === queryKey];
}
