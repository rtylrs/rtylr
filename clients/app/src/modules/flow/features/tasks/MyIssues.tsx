import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { motion } from 'motion/react';
import { ChevronDown, ChevronRight } from 'lucide-react';
import { HelmetContainer } from '@voxire/components';
import { useMyIssues } from './useMyIssues';
import { useFlowStore } from '../../shared/stores/flowStore';
import { apiTaskToTask } from '../../shared/lib/taskMapper';
import { TaskRow } from '../../shared/components/TaskRow';
import { VirtualList } from '../../../../shared/components/VirtualList';
import {
  bucketForMyTask,
  MY_TASK_BUCKET_LABEL_KEY,
  MY_TASK_BUCKET_ORDER,
  MY_TASK_BUCKET_COLLAPSED_BY_DEFAULT,
  type MyTaskBucket,
} from '../../shared/lib/myTasksBuckets';
import { hasQueryFailed } from '../../shared/lib/queryFailureUtils';
import { ListLoadFailed } from '../../shared/components/ListLoadFailed';
import { useUserStore } from '../../shared/stores/userStore';
import { canFlowPermission } from '../../shared/lib/roleUtils';
import { Button } from '../../../../shared/components/ui/button';
import { Plus, ListTodo } from 'lucide-react';
import FilterBar from '../../shared/filters/FilterBar';
import ShowCompletedToggle from '../../shared/filters/ShowCompletedToggle';
import {
  includesClosed,
  isClosedTask as isClosed,
  useShowCompleted,
} from '../../shared/filters/useShowCompleted';
import { useCurrentUserId } from '../../shared/lib/currentUser';
import { useMyTaskFilters } from './useMyTaskFilters';

const MyIssues: React.FC = () => {
  const { t } = useTranslation();
  const access = useUserStore((state) => state.user?.effectiveAccess);
  const canCreate = canFlowPermission('flow:tasks:create', access);
  const myIssuesQuery = useMyIssues();
  const { data: rawTasks = [] } = myIssuesQuery;
  const loadFailed = hasQueryFailed(myIssuesQuery);
  const isLoading = myIssuesQuery.isPending && !loadFailed;
  // GetMyTasks doesn't filter archived server-side, so exclude client-side
  // to match Triage/FocusToday/FlowLayout.
  const tasks = useMemo(() => rawTasks.map(apiTaskToTask).filter((t) => !t.archived), [rawTasks]);
  const selectedTaskIds = useFlowStore((state) => state.selectedTaskIds);
  const setQuickCreateOpen = useFlowStore((state) => state.setQuickCreateOpen);
  const [collapsed, setCollapsed] = useState<ReadonlySet<MyTaskBucket>>(
    MY_TASK_BUCKET_COLLAPSED_BY_DEFAULT
  );
  const [completedCollapsed, setCompletedCollapsed] = useState(false);
  const currentUserId = useCurrentUserId();

  const [showCompleted, setShowCompleted] = useShowCompleted('my-tasks');

  const { state: filterState, fields, matchingIds } = useMyTaskFilters(tasks);
  // Done and cancelled stay out unless asked for, either with the toggle or by
  // filtering on one of those statuses (which would otherwise show nothing).
  const includeClosed = includesClosed(showCompleted, filterState.filters.statuses);
  const inScope = useMemo(
    () => tasks.filter((task) => includeClosed || !isClosed(task)),
    [tasks, includeClosed]
  );
  const shown = useMemo(
    () => (matchingIds === null ? inScope : inScope.filter((task) => matchingIds.has(task.id))),
    [inScope, matchingIds]
  );
  const completed = useMemo(() => shown.filter(isClosed), [shown]);

  const toggle = (bucket: MyTaskBucket): void => {
    setCollapsed((current) => {
      const next = new Set(current);
      if (next.has(bucket)) next.delete(bucket);
      else next.add(bucket);
      return next;
    });
  };

  const byBucket = useMemo(() => {
    const map = new Map<string, typeof tasks>(MY_TASK_BUCKET_ORDER.map((b) => [b, []]));
    for (const task of shown) {
      if (isClosed(task)) continue;
      map.get(bucketForMyTask(task))?.push(task);
    }
    return map;
  }, [shown]);

  return (
    <div className="flex flex-col h-full">
      <HelmetContainer title={`${t('flow.shell.myTasks')} · Flow`} />
      <div
        className="portal-flow-page-header flex items-center justify-between gap-4 px-6 py-5 shrink-0"
        style={{ borderBottom: '1px solid var(--flow-border)' }}
      >
        <div>
          <GuideBeside guide="flow.my-issues" className="gap-4 pe-3.5">
            <h1 className="text-flow-title font-semibold" style={{ color: 'var(--flow-text)' }}>
              {t('flow.shell.myTasks')}
            </h1>
          </GuideBeside>
          {!loadFailed && (
            <p className="text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
              {isLoading
                ? t('flow.myIssues.loading')
                : t('flow.myIssues.taskCount', { count: tasks.length })}
            </p>
          )}
        </div>
        {canCreate && (
          <Button onClick={() => setQuickCreateOpen(true)}>
            <Plus size={16} />
            {t('flow.shell.newTask')}
          </Button>
        )}
      </div>

      {tasks.length > 0 && !loadFailed && (
        <FilterBar
          state={filterState}
          currentUserId={currentUserId}
          fields={fields}
          visible={shown.length}
          total={inScope.length}
          allowDim={false}
          extra={<ShowCompletedToggle pressed={showCompleted} onChange={setShowCompleted} />}
        />
      )}

      <div className="relative flex-1 overflow-y-auto">
        <div className="p-4 space-y-5">
          {tasks.length > 0 && shown.length === 0 && (
            <p
              className="px-1 py-6 text-center text-flow-meta"
              style={{ color: 'var(--flow-text-muted)' }}
            >
              {t('flow.filters.noMatches')}
            </p>
          )}
          {MY_TASK_BUCKET_ORDER.map((bucket, bucketIdx) => {
            const bucketTasks = byBucket.get(bucket) ?? [];
            if (bucketTasks.length === 0) return null;
            const isCollapsed = collapsed.has(bucket);
            return (
              <motion.section
                key={bucket}
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: 0.15, delay: bucketIdx * 0.04 }}
              >
                <h2>
                  <button
                    type="button"
                    onClick={() => toggle(bucket)}
                    aria-expanded={!isCollapsed}
                    aria-controls={`my-tasks-${bucket}`}
                    className="flow-focus flex min-h-11 w-full items-center gap-2 px-1 text-start text-flow-meta font-semibold"
                    style={{ color: 'var(--flow-text)' }}
                  >
                    {isCollapsed ? <ChevronRight size={14} /> : <ChevronDown size={14} />}
                    {t(MY_TASK_BUCKET_LABEL_KEY[bucket])}
                    <span
                      className="rounded-sm px-1.5 py-0.5 text-flow-meta font-medium"
                      style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-muted)' }}
                    >
                      {bucketTasks.length}
                    </span>
                  </button>
                </h2>
                <VirtualList
                  id={`my-tasks-${bucket}`}
                  hidden={isCollapsed}
                  className="rounded-xl overflow-hidden"
                  style={{
                    background: 'var(--flow-card)',
                    border: '1px solid var(--flow-border)',
                  }}
                  count={isCollapsed ? 0 : bucketTasks.length}
                  estimateSize={41}
                  renderRow={(index, rowProps) => (
                    <TaskRow
                      key={bucketTasks[index].id}
                      rowProps={rowProps}
                      task={bucketTasks[index]}
                      showProject
                      selected={selectedTaskIds.includes(bucketTasks[index].id)}
                    />
                  )}
                />
              </motion.section>
            );
          })}

          {completed.length > 0 && (
            <section data-my-tasks-completed>
              <h2>
                <button
                  type="button"
                  onClick={() => setCompletedCollapsed((c) => !c)}
                  aria-expanded={!completedCollapsed}
                  aria-controls="my-tasks-completed"
                  className="flow-focus flex min-h-11 w-full items-center gap-2 px-1 text-start text-flow-meta font-semibold"
                  style={{ color: 'var(--flow-text)' }}
                >
                  {completedCollapsed ? <ChevronRight size={14} /> : <ChevronDown size={14} />}
                  {t('flow.filters.completed')}
                  <span
                    className="rounded-sm px-1.5 py-0.5 text-flow-meta font-medium"
                    style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-muted)' }}
                  >
                    {completed.length}
                  </span>
                </button>
              </h2>
              <VirtualList
                id="my-tasks-completed"
                hidden={completedCollapsed}
                className="rounded-xl overflow-hidden"
                style={{ background: 'var(--flow-card)', border: '1px solid var(--flow-border)' }}
                count={completedCollapsed ? 0 : completed.length}
                estimateSize={41}
                renderRow={(index, rowProps) => (
                  <TaskRow
                    key={completed[index].id}
                    rowProps={rowProps}
                    task={completed[index]}
                    showProject
                    selected={selectedTaskIds.includes(completed[index].id)}
                  />
                )}
              />
            </section>
          )}
        </div>

        {loadFailed && !isLoading && (
          <div className="absolute inset-0 z-10 flex items-center justify-center p-4">
            <div className="w-full max-w-md">
              <ListLoadFailed onRetry={() => void myIssuesQuery.refetch()} />
            </div>
          </div>
        )}

        {tasks.length === 0 && !isLoading && !loadFailed && (
          <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center p-4">
            <div
              className="portal-flow-empty pointer-events-auto w-full max-w-md px-6 py-7 text-center"
              style={{
                background: 'var(--flow-surface)',
              }}
            >
              <div className="portal-flow-empty-icon">
                <ListTodo size={24} />
              </div>
              <h2 className="text-flow-title font-semibold" style={{ color: 'var(--flow-text)' }}>
                {t('flow.myIssues.emptyTitle')}
              </h2>
              <p className="mt-2 text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
                {t('flow.myIssues.emptyDescription')}
              </p>
              {canCreate && (
                <Button type="button" onClick={() => setQuickCreateOpen(true)} className="mt-5">
                  <Plus size={16} />
                  {t('flow.board.addTaskLabel')}
                </Button>
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};

export default MyIssues;
