import { useCallback, useMemo } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import type { RealtimeEvent } from '@voxire/api';

import { getCurrentUserId } from './currentUser';
import { invalidateTaskProgress } from './invalidateTaskProgress';
import { useRealtime } from './realtime';

/** Events that move a project's tasks, cycles and milestones on or off every list. */
const PROJECT_TAKES_ITS_WORK = new Set(['project.archived', 'project.restored', 'project.purged']);

export function useLayoutRealtime(
  businessId: string | undefined,
  userId: string | undefined,
  enabled: boolean
): void {
  const qc = useQueryClient();
  const currentUserId = getCurrentUserId();

  const onEvent = useCallback(
    (e: RealtimeEvent): void => {
      if (e.type.startsWith('notification.')) {
        // Refresh the inbox list, sidebar badge and bell across all user tabs.
        qc.invalidateQueries({ queryKey: ['flow-notifications'] });
        qc.invalidateQueries({ queryKey: ['notifications'] });
        return;
      }
      if (e.actor_id && currentUserId && String(e.actor_id) === currentUserId) {
        return;
      }
      if (e.type.startsWith('project.')) {
        if (PROJECT_TAKES_ITS_WORK.has(e.type)) {
          invalidateTaskProgress(qc);
          // An open page of it says whether it is in the recycle bin.
          qc.invalidateQueries({ queryKey: ['project-v2'] });
        } else {
          qc.invalidateQueries({ queryKey: ['projects'] });
          qc.invalidateQueries({ queryKey: ['projects-v2'] });
        }
        // archived / restored / purged move a project between the list and the
        // recycle bin, so the bin's own query has to refetch too.
        qc.invalidateQueries({ queryKey: ['archived-projects'] });
      }
    },
    [qc, currentUserId]
  );

  const topics = useMemo(() => {
    const t: string[] = [];
    if (businessId) {
      t.push(`business:${businessId}`);
    }
    if (userId) t.push(`user:${userId}`);
    return t;
  }, [businessId, userId]);

  useRealtime(enabled ? topics : [], onEvent);
}
