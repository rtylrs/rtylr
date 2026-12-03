import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import type { ProjectRelease } from '@voxire/voxie/flow/project/v2/types';
import { projectV2 } from '../../shared/lib/clients';

export type { ProjectRelease };

/** A project's releases, newest first, with the tasks each shipped (T-378). */
export function useProjectReleases(projectId: string | undefined) {
  return useQuery({
    queryKey: ['project-releases', projectId],
    queryFn: async () => (await projectV2.listProjectReleases({ id: projectId! })).releases ?? [],
    enabled: !!projectId,
    staleTime: 30 * 1000,
  });
}

/** "Mark released": record that tasks shipped in a version. */
export function useCreateRelease(projectId: string) {
  const qc = useQueryClient();
  const { t } = useTranslation();
  return useMutation({
    mutationFn: (vars: { version: string; taskIds: string[] }) =>
      projectV2.createProjectRelease({ projectId, version: vars.version, taskIds: vars.taskIds }),
    onSuccess: (_data, vars) => {
      qc.invalidateQueries({ queryKey: ['project-releases', projectId] });
      qc.invalidateQueries({ queryKey: ['tasks'] });
      qc.invalidateQueries({ queryKey: ['my-tasks'] });
      toast.success(t('flowToasts.release.created', { version: vars.version.trim() }));
    },
    onError: () => toast.error(t('flowToasts.release.createFailed')),
  });
}
