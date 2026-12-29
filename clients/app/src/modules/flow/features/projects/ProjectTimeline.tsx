import { EmptyState } from '../../../../shared/components/dash/EmptyState';
import React, { useMemo, useState } from 'react';
import { useNavigate, useParams } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { CalendarClock } from 'lucide-react';
import { HelmetContainer } from '@voxire/components';
import { useMediaQuery } from '@voxire/utils';

import { useFlowStore } from '../../shared/stores/flowStore';
import { useTasks } from '../tasks/useTasks';
import { useMilestones } from '../milestones/useMilestones';
import { useProjectRealtime } from '../../shared/lib/useProjectRealtime';
import { useOpenTask } from '../../shared/lib/useOpenTask';
import { isOverdue, todayIso } from '../../shared/lib/dateUtils';
import { cn, formatShortDate } from '../../shared/lib/utils';
import FlowSelect from '../../shared/components/FlowSelect';
import ProjectViewTabs from './ProjectViewTabs';
import { useCurrentProject } from './useCurrentProject';
import { ListLoadFailed } from '../../shared/components/ListLoadFailed';
import { ProjectUnavailable } from '../../shared/components/ProjectUnavailable';
import { hasQueryFailed } from '../../shared/lib/queryFailureUtils';
import { activeTasks } from '../../shared/lib/taskArchiveUtils';
import {
  buildBars,
  daysBetween,
  dependencyArrows,
  flattenRows,
  groupBars,
  timelineWindow,
  type TimelineBar,
  type TimelineGroupBy,
  type TimelineTask,
} from './timeline/timelineModel';

/** Narrow leaves six whole days beside the names on a 390px phone. */
const LABEL_WIDTH = { wide: 260, narrow: 116 } as const;
const HEADER_HEIGHT = 40;
/** Buttons are 44px high on touch, so its rows have to hold that. */
const ROW_HEIGHT = { mouse: 32, touch: 48 } as const;
const BAR_HEIGHT = { mouse: 20, touch: 28 } as const;
const ZOOM_WIDTH = { days: 36, weeks: 14 } as const;
type Zoom = keyof typeof ZOOM_WIDTH;

const DONE_STATUSES = new Set(['done', 'cancelled']);

const ARROW = {
  id: 'timeline-arrow',
  color: 'var(--flow-text-muted)',
  width: 1.5,
  head: 7,
};
const LATE_ARROW = {
  id: 'timeline-arrow-late',
  color: 'var(--flow-danger-fg)',
  width: 2.5,
  head: 5,
};

/**
 * Project Timeline (T-342): one bar per task from its start date to its due
 * date, grouped by assignee or milestone, with an arrow from each blocking
 * task to the task it blocks, marked when the blocker ends too late. Tasks with
 * neither date are listed above the grid. Dates are edited in the task panel or
 * the List; the grid is read-only.
 */
const ProjectTimeline: React.FC = () => {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const openTask = useOpenTask();
  const { projectId = '' } = useParams({ strict: false });
  const [groupBy, setGroupBy] = useState<TimelineGroupBy>('none');
  const [zoom, setZoom] = useState<Zoom>('days');
  const labelWidth = LABEL_WIDTH[useMediaQuery('(min-width: 768px)') ? 'wide' : 'narrow'];
  const input = useMediaQuery('(pointer: coarse)') ? 'touch' : 'mouse';
  const rowHeight = ROW_HEIGHT[input];

  useProjectRealtime(projectId);

  const {
    project,
    isLoading: projectLoading,
    loadFailed: projectLoadFailed,
    refetch: refetchProjects,
  } = useCurrentProject(projectId);
  const tasksQuery = useTasks({ projectId, activeOnly: true, compact: true });
  const { data: apiTasks = [] } = tasksQuery;
  const { data: milestones = [] } = useMilestones(projectId);
  const tasksLoadFailed = hasQueryFailed(tasksQuery);
  const tasksLoading = tasksQuery.isPending && !tasksLoadFailed;
  const today = todayIso();

  const tasks = useMemo(
    (): TimelineTask[] =>
      apiTasks
        .filter((task) => !task.archived && !task.parentTaskId)
        .map((task) => ({
          id: String(task.id),
          title: task.title,
          identifier: task.identifier,
          startDate: task.startDate || undefined,
          dueDate: task.dueDate || undefined,
          done: DONE_STATUSES.has(task.status),
          assigneeId: task.assigneeId ? String(task.assigneeId) : undefined,
          assigneeName: task.assigneeName || undefined,
          milestoneId: task.milestoneId ? String(task.milestoneId) : undefined,
          dependencies: (task.dependencies ?? []).map(String),
        })),
    [apiTasks]
  );
  const days = useMemo(() => timelineWindow(tasks, today), [tasks, today]);
  const groupLabels = useMemo(() => {
    const labels = new Map<string, string>();
    if (groupBy === 'assignee') {
      for (const task of tasks) {
        if (task.assigneeId) labels.set(task.assigneeId, task.assigneeName ?? task.assigneeId);
      }
    } else if (groupBy === 'milestone') {
      for (const m of milestones) labels.set(String(m.id), m.name);
    }
    return labels;
  }, [groupBy, tasks, milestones]);
  const rows = useMemo(() => {
    const bars = buildBars(tasks, days[0]);
    const noneLabel =
      groupBy === 'milestone'
        ? t('flow.projectTimeline.noMilestone')
        : t('flow.projectTimeline.unassigned');
    return flattenRows(groupBars(bars, groupBy, groupLabels, noneLabel), groupBy !== 'none');
  }, [tasks, days, groupBy, groupLabels, t]);
  const arrows = useMemo(() => dependencyArrows(rows), [rows]);
  const lateBlockers = useMemo(() => {
    const nameOf = new Map(tasks.map((task) => [task.id, task.identifier || task.title]));
    const names = new Map<string, string[]>();
    for (const { late, fromTaskId, toTaskId } of arrows) {
      if (!late) continue;
      names.set(toTaskId, [...(names.get(toTaskId) ?? []), nameOf.get(fromTaskId) ?? fromTaskId]);
    }
    return names;
  }, [arrows, tasks]);
  const unscheduled = tasks.filter((task) => !task.startDate && !task.dueDate);

  if (!project) {
    return (
      <ProjectUnavailable
        projectId={projectId}
        isLoading={projectLoading}
        loadFailed={projectLoadFailed}
        onRetry={() => void refetchProjects()}
      />
    );
  }

  // A failed request is not a missing project, and the sentence has to differ.
  if (projectLoadFailed || tasksLoadFailed) {
    return (
      <ListLoadFailed
        onRetry={() => {
          void refetchProjects();
          void tasksQuery.refetch();
        }}
      />
    );
  }

  if (tasksLoading) {
    return (
      <div role="status" className="p-6 text-sm" style={{ color: 'var(--flow-text-muted)' }}>
        {t('flowCommon.loading')}
      </div>
    );
  }

  const barTexts = ({ task, start, end }: TimelineBar) => {
    const dates = {
      start: formatShortDate(start, i18n.language),
      end: formatShortDate(end, i18n.language),
    };
    const blockers = lateBlockers.get(task.id);
    const warning =
      blockers &&
      t('flow.projectTimeline.startsBeforeBlockerEnds', { blockers: blockers.join(', ') });
    const tooltip = `${task.title} · ${dates.start} → ${dates.end}`;
    const label = t('flow.projectTimeline.barLabel', { title: task.title, ...dates });
    return {
      title: warning ? `${tooltip} · ${warning}` : tooltip,
      'aria-label': warning ? `${label}. ${warning}` : label,
    };
  };

  const colWidth = ZOOM_WIDTH[zoom];
  const gridWidth = colWidth * days.length;
  const todayIndex = daysBetween(days[0], today);
  const milestoneMarks = milestones
    .map((m) => ({ id: String(m.id), name: m.name, day: m.targetDate?.slice(0, 10) }))
    .filter((m): m is { id: string; name: string; day: string } => Boolean(m.day))
    .map((m) => ({ ...m, index: daysBetween(days[0], m.day) }))
    .filter((m) => m.index >= 0 && m.index < days.length);

  return (
    <div className="flex flex-col h-full">
      <HelmetContainer title={t('flow.projectTimeline.pageTitle')} />
      <ProjectViewTabs
        guide="flow.project-timeline"
        project={project}
        projectId={projectId}
        taskCount={activeTasks(apiTasks).length}
        onNewTask={() => useFlowStore.getState().setQuickCreateOpen(true)}
        rightSlot={
          <>
            <div className="w-[180px]">
              <FlowSelect
                label={t('flow.projectTimeline.groupBy')}
                value={groupBy}
                options={(['none', 'assignee', 'milestone'] as const).map((value) => ({
                  value,
                  label: t(`flow.projectTimeline.group.${value}`),
                }))}
                onChange={(value) => setGroupBy(value as TimelineGroupBy)}
              />
            </div>
            <div
              className="inline-flex rounded-md p-0.5"
              role="group"
              aria-label={t('flow.projectTimeline.zoom')}
              style={{ border: '1px solid var(--flow-border-control)' }}
            >
              {(['days', 'weeks'] as const).map((value) => (
                <button
                  key={value}
                  type="button"
                  aria-pressed={zoom === value}
                  onClick={() => setZoom(value)}
                  className="px-2 py-0.5 rounded-sm text-flow-meta"
                  style={{
                    background: zoom === value ? 'var(--accent-muted)' : 'transparent',
                    color: 'var(--flow-text)',
                  }}
                >
                  {t(`flow.projectTimeline.zoomLevel.${value}`)}
                </button>
              ))}
            </div>
          </>
        }
      />

      {unscheduled.length > 0 && (
        <div
          className="flex flex-wrap items-center gap-1 px-4 py-2"
          style={{ borderBottom: '1px solid var(--flow-border)' }}
        >
          <span className="text-flow-meta me-1" style={{ color: 'var(--flow-text-dim)' }}>
            {t('flow.projectTimeline.unscheduled', { count: unscheduled.length })}
          </span>
          {unscheduled.slice(0, 12).map((task) => (
            <button
              key={task.id}
              type="button"
              onClick={() => openTask(task.id)}
              className="text-flow-meta px-1.5 py-0.5 rounded-sm hover:underline"
              style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-muted)' }}
            >
              {task.title}
            </button>
          ))}
          {unscheduled.length > 12 && (
            <span className="text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
              {t('flow.projectTimeline.more', { count: unscheduled.length - 12 })}
            </span>
          )}
        </div>
      )}

      {/* Time runs left to right in Arabic too, and the scroller has to be
          left to right as well or it opens scrolled to the far end. The labels
          inside still follow the reading direction. */}
      <div
        className="min-h-0 flex-1 overflow-auto"
        // A bar that takes the focus stops clear of the sticky column and header.
        style={{ direction: 'ltr', scrollPaddingLeft: labelWidth, scrollPaddingTop: HEADER_HEIGHT }}
      >
        {rows.length === 0 ? (
          <EmptyState
            icon={CalendarClock}
            title={t('flow.projectTimeline.emptyTitle')}
            description={t('flow.projectTimeline.emptyDescription')}
            action={{
              label: t('flow.projectTimeline.goToBoardCta'),
              onClick: () => navigate({ to: '/flow/p/$projectId/list', params: { projectId } }),
            }}
          />
        ) : (
          <div className="inline-block min-w-full">
            <div
              className="sticky top-0 z-10 flex"
              style={{
                background: 'var(--flow-surface)',
                borderBottom: '1px solid var(--flow-border)',
              }}
            >
              <div
                className="sticky left-0 z-10 shrink-0 px-2 py-2 text-flow-meta font-semibold md:px-3"
                dir="auto"
                style={{
                  width: labelWidth,
                  background: 'var(--flow-surface)',
                  color: 'var(--flow-text-dim)',
                  borderRight: '1px solid var(--flow-border)',
                }}
              >
                {t('flow.projectTimeline.taskColumn')}
              </div>
              <div className="relative" style={{ width: gridWidth, height: HEADER_HEIGHT }}>
                {days.map((day, i) => {
                  const date = new Date(`${day}T00:00:00`);
                  const label = zoom === 'days' ? true : date.getDay() === 1 || i === 0;
                  if (!label) return null;
                  return (
                    <div
                      key={day}
                      className="absolute top-0 flex flex-col items-center justify-center text-flow-meta"
                      style={{
                        left: i * colWidth,
                        width: zoom === 'days' ? colWidth : colWidth * 7,
                        height: HEADER_HEIGHT,
                        alignItems: zoom === 'days' ? 'center' : 'flex-start',
                        color: i === todayIndex ? 'var(--accent)' : 'var(--flow-text-dim)',
                      }}
                    >
                      {zoom === 'days' ? (
                        <>
                          <span>
                            {date.toLocaleDateString(i18n.language, { weekday: 'narrow' })}
                          </span>
                          <span className="font-semibold">{date.getDate()}</span>
                        </>
                      ) : (
                        <span className="font-semibold ps-1">
                          {formatShortDate(day, i18n.language)}
                        </span>
                      )}
                    </div>
                  );
                })}
                {milestoneMarks.map((m) => (
                  <span
                    key={m.id}
                    className="absolute bottom-0.5 h-2.5 w-2.5 rotate-45"
                    style={{
                      left: m.index * colWidth + colWidth / 2 - 5,
                      background: 'var(--flow-warn-fg)',
                    }}
                    title={`${m.name} · ${formatShortDate(m.day, i18n.language)}`}
                    aria-label={m.name}
                    role="img"
                  />
                ))}
              </div>
            </div>

            <div className="relative">
              {rows.map((row) =>
                row.kind === 'group' ? (
                  <div
                    key={`g-${row.key}`}
                    className="flex items-center"
                    style={{
                      height: rowHeight,
                      background: 'var(--flow-hover)',
                      borderBottom: '1px solid var(--flow-border)',
                    }}
                  >
                    <div
                      className="sticky left-0 z-[1] flex h-full items-center gap-1 px-2 text-flow-meta font-semibold md:px-3"
                      dir="auto"
                      style={{
                        width: labelWidth,
                        color: 'var(--flow-text)',
                        // The row's tint on a solid base, so the today line and
                        // the arrows do not show through once the grid slides.
                        background:
                          'linear-gradient(var(--flow-hover), var(--flow-hover)) var(--flow-surface)',
                      }}
                    >
                      <span className="min-w-0 truncate">{row.label}</span>{' '}
                      <span className="shrink-0" style={{ color: 'var(--flow-text-dim)' }}>
                        {row.count}
                      </span>
                    </div>
                  </div>
                ) : (
                  <div
                    key={row.bar.task.id}
                    className="flex items-stretch hover:bg-[var(--flow-hover)]"
                    style={{ height: rowHeight, borderBottom: '1px solid var(--flow-border)' }}
                  >
                    <button
                      type="button"
                      onClick={() => openTask(row.bar.task.id)}
                      className="sticky left-0 z-[1] flex shrink-0 items-center px-2 text-start text-flow-meta md:px-3"
                      style={{
                        width: labelWidth,
                        background: 'var(--flow-surface)',
                        color: row.bar.task.done ? 'var(--flow-text-dim)' : 'var(--flow-text)',
                        borderRight: '1px solid var(--flow-border)',
                      }}
                    >
                      {row.bar.task.identifier && (
                        <span
                          className="sr-only md:not-sr-only md:me-1.5 md:shrink-0"
                          dir="ltr"
                          style={{ color: 'var(--flow-text-dim)' }}
                        >
                          {row.bar.task.identifier}{' '}
                        </span>
                      )}
                      <span
                        // A title in another script is cut at its own end.
                        dir="auto"
                        className={cn(
                          'min-w-0 flex-1 break-words md:truncate',
                          input === 'touch' ? 'line-clamp-2 md:block' : 'truncate',
                          row.bar.task.identifier && 'md:flex-initial'
                        )}
                      >
                        {row.bar.task.title}
                      </span>
                    </button>
                    <div className="relative" style={{ width: gridWidth }}>
                      <button
                        type="button"
                        onClick={() => openTask(row.bar.task.id)}
                        className="absolute flex items-center rounded-sm text-flow-meta"
                        style={{
                          left: row.bar.offset * colWidth + 2,
                          width: Math.max(row.bar.span * colWidth - 4, 12),
                          // A finger gets the row's full height, a mouse the bar itself.
                          ...(input === 'touch' ? { top: 0, bottom: 0 } : { top: 6 }),
                          color: 'var(--flow-on-accent)',
                        }}
                        {...barTexts(row.bar)}
                      >
                        <span
                          data-timeline-bar
                          className="flex w-full items-center overflow-hidden whitespace-nowrap rounded-sm px-2"
                          style={{
                            height: BAR_HEIGHT[input],
                            background: row.bar.task.done
                              ? 'var(--flow-border-control)'
                              : isOverdue(row.bar.end) && !row.bar.task.done
                                ? 'var(--flow-warn-fg)'
                                : project.color,
                          }}
                        >
                          <span className="truncate" dir="auto">
                            {zoom === 'days' || row.bar.span > 5 ? row.bar.task.title : ''}
                          </span>
                        </span>
                      </button>
                    </div>
                  </div>
                )
              )}

              {/* Today, then the dependency arrows, over the grid. */}
              <svg
                className="pointer-events-none absolute top-0"
                style={{ left: labelWidth }}
                width={gridWidth}
                height={rows.length * rowHeight}
                aria-hidden="true"
              >
                <defs>
                  {[ARROW, LATE_ARROW].map(({ id, color, head }) => (
                    <marker
                      key={id}
                      id={id}
                      viewBox="0 0 8 8"
                      refX="7"
                      refY="4"
                      markerWidth={head}
                      markerHeight={head}
                      orient="auto-start-reverse"
                    >
                      <path d="M0,0 L8,4 L0,8 z" fill={color} />
                    </marker>
                  ))}
                </defs>
                {todayIndex >= 0 && todayIndex < days.length && (
                  <line
                    x1={todayIndex * colWidth + colWidth / 2}
                    x2={todayIndex * colWidth + colWidth / 2}
                    y1={0}
                    y2={rows.length * rowHeight}
                    stroke="var(--accent)"
                    strokeDasharray="3 3"
                  />
                )}
                {arrows.map((arrow) => {
                  const look = arrow.late ? LATE_ARROW : ARROW;
                  const x1 = arrow.fromDay * colWidth - 2;
                  const y1 = arrow.fromRow * rowHeight + rowHeight / 2;
                  const x2 = arrow.toDay * colWidth + 2;
                  const y2 = arrow.toRow * rowHeight + rowHeight / 2;
                  const elbow = Math.max(x1 + 8, Math.min(x2 - 8, x1 + 8));
                  const d =
                    x2 - 8 >= x1
                      ? `M${x1},${y1} H${elbow} V${y2} H${x2}`
                      : `M${x1},${y1} h8 V${(y1 + y2) / 2} H${x2 - 8} V${y2} H${x2}`;
                  return (
                    <path
                      key={`${arrow.fromTaskId}-${arrow.toTaskId}`}
                      d={d}
                      fill="none"
                      stroke={look.color}
                      strokeWidth={look.width}
                      markerEnd={`url(#${look.id})`}
                    />
                  );
                })}
              </svg>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};

export default ProjectTimeline;
