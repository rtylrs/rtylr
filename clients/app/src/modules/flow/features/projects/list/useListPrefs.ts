import { useUserStore } from '../../../shared/stores/userStore';
import { useUserProjectPref } from '../../../shared/lib/useUserProjectPref';
import { parseListGroupBy, type ListGroupKey } from './listGroupBy';
import { normalizeListPrefs, type ListColumnPrefs } from './listColumns';

// Read straight from the store rather than through currentUser, whose other
// hooks pull in the project member queries.
const useUserId = (): string | null =>
  useUserStore((state) => (state.user?.id === undefined ? null : String(state.user.id)));

/**
 * The List's columns, widths and sort for the signed-in user on one project.
 * Kept on their account (see useUserProjectPref). The last value is false
 * while a browser with no copy waits for it.
 */
export function useListPrefs(
  projectId: string
): [ListColumnPrefs, (update: (prefs: ListColumnPrefs) => ListColumnPrefs) => void, boolean] {
  return useUserProjectPref('list-columns', useUserId(), projectId, normalizeListPrefs);
}

/** How the List groups its tasks for the signed-in user on one project. */
export function useListGroupBy(
  projectId: string
): [ListGroupKey, (key: ListGroupKey) => void, boolean] {
  const [groupBy, change, ready] = useUserProjectPref(
    'list-groups',
    useUserId(),
    projectId,
    parseListGroupBy
  );
  return [
    groupBy.groupBy,
    (key) => change((c) => (c.groupBy === key ? c : { groupBy: key })),
    ready,
  ];
}
