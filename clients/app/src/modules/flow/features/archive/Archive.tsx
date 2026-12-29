import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { EmptyState } from '../../../../shared/components/dash/EmptyState';
import React, { useMemo } from 'react';
import { useOpenTask } from '../../shared/lib/useOpenTask';
import { useNavigate } from '@tanstack/react-router';
import { Archive as ArchiveIcon, RotateCcw } from 'lucide-react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';

import { useTasks, useUpdateTask } from '../tasks/useTasks';
import type { ApiTask } from '../../shared/services/flowApi';
import { archivedTasks } from '../../shared/lib/taskArchiveUtils';
import PriorityIcon from '../../shared/components/PriorityIcon';
import { hasQueryFailed } from '../../shared/lib/queryFailureUtils';
import { ListLoadFailed } from '../../shared/components/ListLoadFailed';
import { TaskRowSkeleton } from '../../shared/components/Skeleton';
import { useCanEditTaskIn } from '../../shared/lib/currentUser';
import { VirtualList } from '../../../../shared/components/VirtualList';

const Archive: React.FC = () => {
  const { t } = useTranslation();
  const openTask = useOpenTask();
  const navigate = useNavigate();
  const tasksQuery = useTasks({ activeOnly: false });
  const { data: apiTasks = [] } = tasksQuery;
  const loadFailed = hasQueryFailed(tasksQuery);
  const isLoading = tasksQuery.isPending && !loadFailed;
  // The count and the empty state both assert a fact. apiTasks is [] until the
  // query resolves, so before this the screen said "0 archived tasks" and
  // "Nothing archived" while archived tasks existed.
  const resolved = !isLoading && !loadFailed;
  const restoreTask = useUpdateTask('flowToasts.task.restoreFailed');

  const archived = useMemo(() => archivedTasks(apiTasks as ApiTask[]), [apiTasks]);
  const projectIds = useMemo(() => archived.map((task) => String(task.projectId)), [archived]);
  const canEditIn = useCanEditTaskIn(projectIds);

  return (
    <div className="flex flex-col h-full">
      <HelmetContainer title={`${t('flowArchive.title')} · Flow`} />
      <div className="px-6 py-4 shrink-0" style={{ borderBottom: '1px solid var(--flow-border)' }}>
        <GuideBeside guide="flow.archive" className="gap-4 pe-3.5">
          <h1 className="text-flow-title font-semibold" style={{ color: 'var(--flow-text)' }}>
            {t('flowArchive.title')}
          </h1>
        </GuideBeside>
        {resolved && (
          <p className="text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
            {t('flowArchive.count', { count: archived.length })}
          </p>
        )}
        {/* Archiving is not deleting, and nothing on this screen said so. */}
        <p className="mt-1 max-w-[60ch] text-flow-body" style={{ color: 'var(--flow-text-muted)' }}>
          {t('flowArchive.explanation')}
        </p>
      </div>
      <div className="flex-1 overflow-y-auto">
        {isLoading ? (
          <div className="px-6 py-4">
            <TaskRowSkeleton />
            <TaskRowSkeleton />
            <TaskRowSkeleton />
          </div>
        ) : loadFailed ? (
          <ListLoadFailed onRetry={() => void tasksQuery.refetch()} />
        ) : archived.length === 0 ? (
          <EmptyState
            icon={ArchiveIcon}
            title={t('flowArchive.emptyTitle')}
            description={t('flowArchive.emptyDescription')}
            action={{
              label: t('flowArchive.emptyCta'),
              onClick: () => navigate({ to: '/flow/my-issues' }),
            }}
          />
        ) : (
          <VirtualList
            count={archived.length}
            estimateSize={45}
            renderRow={(index, rowProps) => {
              const task = archived[index];
              return (
                <div
                  key={task.id}
                  {...rowProps}
                  className="flex items-center gap-3 px-4 py-3 sm:px-6 hover:bg-[var(--flow-hover)] group"
                  style={{ borderBottom: '1px solid var(--flow-border)' }}
                >
                  {/* The glyph and title dim together, S-14's 62%. Restore stays
                  outside this wrapper: dimming the row as a whole would take
                  the one control on it down with the content. */}
                  <span className="flex min-w-0 flex-1 items-center gap-3 opacity-[0.62]">
                    <PriorityIcon priority={task.priority} size={12} />
                    <button
                      type="button"
                      onClick={() => openTask(String(task.id))}
                      className="min-w-0 flex-1 truncate text-start text-flow-meta"
                      style={{ color: 'var(--flow-text-muted)', textDecoration: 'line-through' }}
                    >
                      {task.title}
                    </button>
                  </span>
                  <span
                    className="text-flow-meta shrink-0 hidden group-hover:inline"
                    style={{ color: 'var(--flow-text-dim)' }}
                  >
                    {task.projectName}
                  </span>
                  {canEditIn(String(task.projectId)) && (
                    <button
                      type="button"
                      onClick={() =>
                        restoreTask.mutate(
                          { id: task.id, data: { archived: false } },
                          {
                            onSuccess: () => toast.success(t('flowToasts.task.restored')),
                          }
                        )
                      }
                      disabled={restoreTask.isPending}
                      className="flow-reveal-on-hover flex min-h-[44px] shrink-0 items-center gap-1 rounded-sm px-2 py-1 text-flow-meta font-medium md:min-h-0"
                      style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-muted)' }}
                      title={t('flowArchive.restoreTitle')}
                    >
                      <RotateCcw size={10} /> {t('flowArchive.restore')}
                    </button>
                  )}
                </div>
              );
            }}
          />
        )}
      </div>
    </div>
  );
};

export default Archive;
