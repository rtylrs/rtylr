import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { projectV2 } from '../../shared/lib/clients';
import { invalidateTaskProgress } from '../../shared/lib/invalidateTaskProgress';

export function useRestoreProject() {
  const qc = useQueryClient();
  const { t } = useTranslation();
  return useMutation({
    mutationFn: async (id: string) => {
      await projectV2.restoreProject({ id });
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['archived-projects'] });
      // Both project lists, and the tasks, cycles and milestones that come
      // back with the project.
      invalidateTaskProgress(qc);
      qc.invalidateQueries({ queryKey: ['project-v2'] });
      toast.success(t('flow.bin.restored'));
    },
    onError: () => toast.error(t('flowToasts.project.restoreFailed')),
  });
}

export function usePurgeProject() {
  const qc = useQueryClient();
  const { t } = useTranslation();
  return useMutation({
    mutationFn: async (id: string) => {
      await projectV2.purgeProject({ id });
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['archived-projects'] });
      // The Archive page still lists tasks that were archived inside it.
      invalidateTaskProgress(qc);
      toast.success(t('flow.bin.purged'));
    },
    onError: () => toast.error(t('flowToasts.project.purgeFailed')),
  });
}
