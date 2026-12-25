import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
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

/** The signed-in person's guide choices. Undefined until known. */
export function useGuidePreferences(
  userId: string | number | undefined
): GuidePreferences | undefined {
  const { data } = useQuery({
    queryKey: [...guidePreferencesKey, userId],
    queryFn: async () => normalizeGuide((await portalGuideClient.getGuidePreferences({})).guide),
    staleTime: 60_000,
    enabled: userId !== undefined,
  });
  return data;
}

export function useSaveGuidePreferences(userId: string | number | undefined) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const key = [...guidePreferencesKey, userId];
  const mutationKey = [...guidePreferencesKey, 'save', userId];
  return useMutation({
    mutationKey,
    // One request at a time, so the server applies changes in click order.
    scope: { id: mutationKey.join(':') },
    mutationFn: async (request: SaveGuidePreferencesRequest) =>
      normalizeGuide((await portalGuideClient.saveGuidePreferences(request)).guide),
    onMutate: async (request) => {
      await queryClient.cancelQueries({ queryKey: key });
      const previous = queryClient.getQueryData<GuidePreferences>(key);
      if (previous) queryClient.setQueryData(key, applyGuideChange(previous, request));
      return { previous };
    },
    onError: (_error, _request, context) => {
      queryClient.setQueryData(key, context?.previous);
      // Not awaited: the next queued save must not wait for this refetch.
      void queryClient.invalidateQueries({ queryKey: key });
      toast.error(t('guide.saveFailed'));
    },
    onSuccess: async (guide) => {
      // With another save still queued, this answer lacks that change.
      if (queryClient.isMutating({ mutationKey }) > 1) return;
      await queryClient.cancelQueries({ queryKey: key });
      queryClient.setQueryData(key, guide);
    },
  });
}
