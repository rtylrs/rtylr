import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import type { ProjectRelease } from '@voxire/voxie/flow/project/v2/types';
import { ApiError } from '@voxire/voxie/flow/project/v2/client';
import { projectV2 } from '../../shared/lib/clients';

export type { ProjectRelease };

/** Releases per page in the Releases view. */
export const RELEASES_PAGE_SIZE = 20;

/** The most tasks one "Mark released" may list, as the API allows. */
export const MAX_RELEASE_TASKS = 500;

/**
 * A project's releases, newest first, a page at a time, with the tasks each
 * shipped (T-378).
 */
export function useProjectReleases(projectId: string | undefined, enabled = true) {
  return useInfiniteQuery({
    queryKey: ['project-releases', projectId],
    queryFn: async ({ pageParam }) => {
      const res = await projectV2.listProjectReleases({
        id: projectId!,
        page: pageParam,
        limit: RELEASES_PAGE_SIZE,
      });
      return {
        releases: res.releases ?? [],
        totalPages: res.pagination?.totalPages ?? 1,
        page: pageParam,
      };
    },
    initialPageParam: 1,
    getNextPageParam: (last) => (last.page < last.totalPages ? last.page + 1 : undefined),
    enabled: enabled && !!projectId,
    staleTime: 30 * 1000,
  });
}

// The server's own reason ("a release needs at least one task...") beats a
// generic failure.
function failureMessage(error: unknown, fallback: string): string {
  return error instanceof ApiError && error.message ? error.message : fallback;
}

function invalidateReleased(qc: ReturnType<typeof useQueryClient>, projectId: string) {
  qc.invalidateQueries({ queryKey: ['project-releases', projectId] });
  qc.invalidateQueries({ queryKey: ['tasks'] });
  qc.invalidateQueries({ queryKey: ['task'] });
  qc.invalidateQueries({ queryKey: ['my-tasks'] });
}

/** "Mark released": record that tasks shipped in a version. */
export function useCreateRelease(projectId: string) {
  const qc = useQueryClient();
  const { t } = useTranslation();
  return useMutation({
    mutationFn: (vars: { version: string; taskIds: string[] }) =>
      projectV2.createProjectRelease({ projectId, version: vars.version, taskIds: vars.taskIds }),
    onSuccess: (_data, vars) => {
      invalidateReleased(qc, projectId);
      toast.success(t('flowToasts.release.created', { version: vars.version.trim() }));
    },
    onError: (error) => toast.error(failureMessage(error, t('flowToasts.release.createFailed'))),
  });
}

/** Undo a release: its tasks are unreleased and can ship again. */
export function useDeleteRelease(projectId: string) {
  const qc = useQueryClient();
  const { t } = useTranslation();
  return useMutation({
    mutationFn: (releaseId: string) => projectV2.deleteProjectRelease({ id: releaseId }),
    onSuccess: () => {
      invalidateReleased(qc, projectId);
      toast.success(t('flowToasts.release.deleted'));
    },
    onError: (error) => toast.error(failureMessage(error, t('flowToasts.release.deleteFailed'))),
  });
}

/**
 * A release's saved changelog (T-382), read when its dialog opens. The
 * internal version is empty, and `internalVisible` false, below project
 * member.
 */
export function useReleaseChangelog(releaseId: string, enabled: boolean) {
  return useQuery({
    queryKey: ['release-changelog', releaseId],
    queryFn: () => projectV2.getReleaseChangelog({ id: releaseId }),
    enabled,
  });
}

/** Saves a release's edited changelogs (T-382). */
export function useSaveChangelog(projectId: string) {
  const qc = useQueryClient();
  const { t } = useTranslation();
  return useMutation({
    mutationFn: (vars: { releaseId: string; internal: string; client: string; language: string }) =>
      projectV2.saveReleaseChangelog({
        id: vars.releaseId,
        changelogInternal: vars.internal,
        changelogClient: vars.client,
        language: vars.language,
      }),
    onSuccess: (_data, vars) => {
      qc.invalidateQueries({ queryKey: ['project-releases', projectId] });
      qc.invalidateQueries({ queryKey: ['release-changelog', vars.releaseId] });
      toast.success(t('flowToasts.release.changelogSaved'));
    },
    onError: (error) =>
      toast.error(failureMessage(error, t('flowToasts.release.changelogSaveFailed'))),
  });
}

/**
 * Marks a released task internal only, leaving it out of the client
 * changelog. The dialog shows the tick at once and undoes it in the call's
 * own onError.
 */
export function useSetReleaseTaskInternal(projectId: string) {
  const qc = useQueryClient();
  const { t } = useTranslation();
  return useMutation({
    mutationFn: (vars: { releaseId: string; taskId: string; internalOnly: boolean }) =>
      projectV2.setReleaseTaskInternal({
        id: vars.releaseId,
        taskId: vars.taskId,
        internalOnly: vars.internalOnly,
      }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['project-releases', projectId] }),
    onError: (error) => toast.error(failureMessage(error, t('flowToasts.release.internalFailed'))),
  });
}
