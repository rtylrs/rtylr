import { useCallback, useMemo } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import type { RealtimeEvent } from '@voxire/api';

import { getCurrentUserId } from './currentUser';
import { useRealtime } from './realtime';

/**
 * Subscribe to a project's realtime channel and invalidate the query
 * caches every consumer of that project cares about. Every project
 * view (Board, List, Timeline, Calendar, Dashboard, Overview) renders
 * the same tasks/columns/overview queries, so extracting the fanout
 * logic here keeps us from reinventing it per screen and keeps the
 * invalidation set in sync.
 *
 * Events the current user caused are skipped - react-query's mutation
 * onSuccess has already invalidated, refetching twice is wasteful and
 * produces flicker when an optimistic UI is in flight.
 *
 * Pass an empty string (or no projectId) to disable - the hook becomes
 * a no-op. This is safer than requiring callers to branch.
 */
export function useProjectRealtime(projectId: string | undefined): void {
  const qc = useQueryClient();
  const currentUserId = getCurrentUserId();

  const onEvent = useCallback(
    (e: RealtimeEvent) => {
      if (e.actor_id && currentUserId && String(e.actor_id) === currentUserId) {
        return;
      }
      // The project's cycle list and any open cycle page. A cycle's page is
      // keyed by its id, not the project's, so it needs its own prefix.
      const invalidateProjectCycles = () => {
        qc.invalidateQueries({ queryKey: ['cycles', projectId] });
        qc.invalidateQueries({ queryKey: ['cycles', 'detail'] });
      };
      // Project progress shown outside this project's views: the project
      // lists, epic and milestone rollups, and the Insights dashboards.
      const invalidateProjectProgress = () => {
        qc.invalidateQueries({ queryKey: ['projects'] });
        qc.invalidateQueries({ queryKey: ['projects-v2'] });
        qc.invalidateQueries({ queryKey: ['epic-rollups', projectId] });
        qc.invalidateQueries({ queryKey: ['insights-dashboard-project', projectId] });
        qc.invalidateQueries({ queryKey: ['insights-dashboard-projects'] });
        qc.invalidateQueries({ queryKey: ['insights-dashboard-work'] });
      };
      // Invalidation is keyed by prefix - react-query invalidates every
      // query whose key starts with the given array, which is exactly
      // what we want here (any filter of tasks, columns for this
      // project, the overview aggregate, etc.).
      if (e.type.startsWith('task.') || e.type.startsWith('column.')) {
        qc.invalidateQueries({ queryKey: ['tasks'] });
        // A deploy or a teammate's Mark released changes the Releases view (T-378).
        qc.invalidateQueries({ queryKey: ['project-releases', projectId] });
        // `my-tasks` is a separate key from `tasks`, so the line above does
        // not cover it. Any task in this project can be assigned to the
        // current user, which means a teammate's edit can change what My
        // tasks and Today should show. Every task mutation in useTasks.ts
        // already invalidates both keys together; realtime has to match, or
        // the cache stays stale until the 60s staleTime lapses
        // (refetchOnWindowFocus is off, so nothing else refreshes it).
        qc.invalidateQueries({ queryKey: ['my-tasks'] });
        qc.invalidateQueries({ queryKey: ['columns', projectId] });
        qc.invalidateQueries({ queryKey: ['project-overview', projectId] });
        qc.invalidateQueries({ queryKey: ['milestones', projectId] });
        // A task's estimate, assignee or status changes its cycle's totals
        // and capacity, and a cycle move arrives as task.updated.
        invalidateProjectCycles();
        qc.invalidateQueries({ queryKey: ['cycle-capacity'] });
        invalidateProjectProgress();
      }
      // Started, completed, created or edited cycles: the Backlog sections, the
      // Cycles page, a cycle's own page and every task's cycle field.
      if (e.type.startsWith('cycle.')) {
        invalidateProjectCycles();
        qc.invalidateQueries({ queryKey: ['cycle-capacity'] });
        qc.invalidateQueries({ queryKey: ['tasks'] });
        qc.invalidateQueries({ queryKey: ['task'] });
        invalidateProjectProgress();
      }
      // The server names these `status.*`; `column.*` writes the same rows,
      // because a project's board columns are its statuses.
      if (
        e.type.startsWith('status.') ||
        e.type.startsWith('flowStatus.') ||
        e.type.startsWith('column.')
      ) {
        // A status rename/recolour changes the projections returned with every
        // task row, not just the status list. Keep all task consumers in sync.
        qc.invalidateQueries({ queryKey: ['statuses', projectId] });
        qc.invalidateQueries({ queryKey: ['tasks'] });
        qc.invalidateQueries({ queryKey: ['my-tasks'] });
        qc.invalidateQueries({ queryKey: ['task'] });
      }
      // A teammate saved a changelog or marked a task internal (T-382).
      if (e.type.startsWith('release.')) {
        qc.invalidateQueries({ queryKey: ['project-releases', projectId] });
        qc.invalidateQueries({ queryKey: ['release-changelog', String(e.entity_id ?? '')] });
      }
      if (e.type.startsWith('project.')) {
        qc.invalidateQueries({ queryKey: ['projects'] });
        qc.invalidateQueries({ queryKey: ['projects-v2'] });
        qc.invalidateQueries({ queryKey: ['project-overview', projectId] });
      }
    },
    [qc, projectId, currentUserId]
  );

  const topics = useMemo(() => (projectId ? [`project:${projectId}`] : []), [projectId]);
  useRealtime(topics, onEvent);
}
