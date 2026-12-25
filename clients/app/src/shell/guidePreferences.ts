import { type QueryClient, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { createOneKitClient } from '@voxire/api';
import { PortalGuideServiceClient } from '@voxire/voxie/hub/portal/v1/client';
import type {
  GuidePreferences as WireGuidePreferences,
  SaveGuidePreferencesRequest,
} from '@voxire/voxie/hub/portal/v1/types';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

export interface GuidePreferences {
  enabled: boolean;
  dismissed: string[];
  introSeen: boolean;
}

export const portalGuideClient = createOneKitClient(PortalGuideServiceClient, 'dash');
export const guidePreferencesKey = ['portal-guide'] as const;

/** The server leaves default values out of its JSON. */
export function normalizeGuide(wire: WireGuidePreferences | undefined): GuidePreferences {
  return {
    enabled: wire?.enabled ?? false,
    dismissed: wire?.dismissed ?? [],
    introSeen: wire?.introSeen ?? false,
  };
}

/** What the screen should show right after a change, before the server answers. */
export function applyGuideChange(
  current: GuidePreferences,
  change: SaveGuidePreferencesRequest
): GuidePreferences {
  const dismissed = new Set(change.restoreAll ? [] : current.dismissed);
  change.restore?.forEach((id) => dismissed.delete(id));
  change.dismiss?.forEach((id) => dismissed.add(id));
  return {
    enabled: change.enabled ?? current.enabled,
    dismissed: [...dismissed].sort(),
    introSeen: change.introSeen ?? current.introSeen,
  };
}

interface SaveLedger {
  /** The last answer from the server. */
  confirmed?: GuidePreferences;
  /** Saves not yet answered, oldest first. */
  pending: { request: SaveGuidePreferencesRequest }[];
}

// Kept in the query cache so every component saving for one person shares it,
// and clearing the cache forgets it.
function saveLedger(queryClient: QueryClient, userId: string | number | undefined): SaveLedger {
  const ledgerKey = ['portal-guide-saves', userId];
  const existing = queryClient.getQueryData<SaveLedger>(ledgerKey);
  if (existing) return existing;
  const ledger: SaveLedger = { pending: [] };
  queryClient.setQueryDefaults(ledgerKey, { gcTime: Infinity });
  queryClient.setQueryData(ledgerKey, ledger);
  return ledger;
}

function withPending(confirmed: GuidePreferences, ledger: SaveLedger): GuidePreferences {
  return ledger.pending.reduce((shown, save) => applyGuideChange(shown, save.request), confirmed);
}

/** The signed-in person's guide choices. Undefined until known. */
export function useGuidePreferences(
  userId: string | number | undefined
): GuidePreferences | undefined {
  const queryClient = useQueryClient();
  const { data } = useQuery({
    queryKey: [...guidePreferencesKey, userId],
    queryFn: async ({ signal }) => {
      const { guide } = await portalGuideClient.getGuidePreferences({});
      const answer = normalizeGuide(guide);
      const ledger = saveLedger(queryClient, userId);
      // A cancelled read may be older than the last saved answer.
      if (!signal.aborted) ledger.confirmed = answer;
      return withPending(answer, ledger);
    },
    staleTime: 60_000,
    enabled: userId !== undefined,
  });
  return data;
}

export function useSaveGuidePreferences(userId: string | number | undefined) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const key = [...guidePreferencesKey, userId];
  const show = (ledger: SaveLedger) => {
    if (ledger.confirmed) {
      queryClient.setQueryData(key, withPending(ledger.confirmed, ledger));
    }
  };
  const settle = (save: SaveLedger['pending'][number] | undefined) => {
    const ledger = saveLedger(queryClient, userId);
    ledger.pending = ledger.pending.filter((other) => other !== save);
    return ledger;
  };
  return useMutation({
    // A user change then resets the observer, so a pending save keeps its own user's callbacks.
    mutationKey: [...guidePreferencesKey, 'save', userId],
    // One request at a time, so the server applies changes in click order.
    scope: { id: `portal-guide-save:${userId}` },
    // Fails at once when offline; waiting would lose the change with the page.
    networkMode: 'always',
    mutationFn: async (request: SaveGuidePreferencesRequest) =>
      normalizeGuide((await portalGuideClient.saveGuidePreferences(request)).guide),
    onMutate: async (request) => {
      const ledger = saveLedger(queryClient, userId);
      const save = { request };
      ledger.pending = [...ledger.pending, save];
      await queryClient.cancelQueries({ queryKey: key });
      show(ledger);
      return { save };
    },
    onError: (_error, _request, context) => {
      show(settle(context?.save));
      // Not awaited: the next queued save must not wait for this refetch.
      void queryClient.invalidateQueries({ queryKey: key });
      toast.error(t('guide.saveFailed'));
    },
    onSuccess: async (guide, _request, context) => {
      await queryClient.cancelQueries({ queryKey: key });
      const ledger = settle(context?.save);
      ledger.confirmed = guide;
      show(ledger);
    },
  });
}
