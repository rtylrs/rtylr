import React, { useState } from 'react';
import { useOpenTask } from '../lib/useOpenTask';
import { dueState } from '../lib/dateUtils';
import { useTranslation } from 'react-i18next';
import { Task, useFlowStore } from '../stores/flowStore';
import { useLabels } from '../../features/tasks/useLabels';
import { labelsForTask } from '../lib/taskLabelUtils';
import { formatDueDate, cn } from '../lib/utils';
import PriorityIcon from './PriorityIcon';
import StatusIcon from './StatusIcon';
import AssigneeAvatar from './AssigneeAvatar';
import BlockedBadge from './BlockedBadge';
import ChecksDot from './ChecksDot';
import ReleasedBadge from './ReleasedBadge';
import { Check } from 'lucide-react';
import { TaskContextMenu, ContextMenuState } from './TaskContextMenu';
import EpicChip from './EpicChip';
import TaskTypeIcon from './TaskTypeIcon';
import CrmRecordLink from './CrmRecordLink';
import { withAlpha, onTint } from '../lib/colorUtils';
import type { RowProps } from '../../../../shared/hooks/useVirtualRows';

interface TaskRowProps {
  task: Task;
  showProject?: boolean;
  selected?: boolean;
  onSelect?: (e: React.MouseEvent | React.KeyboardEvent) => void;
  /** From a windowed list (see VirtualList). */
  rowProps?: RowProps;
}

export const TaskRow: React.FC<TaskRowProps> = ({
  task,
  showProject,
  selected,
  onSelect,
  rowProps,
}) => {
  const { t } = useTranslation();
  const openTask = useOpenTask();
  // Selectors, not the whole store: a list renders hundreds of these, and any
  // store change would otherwise re-render every one.
  const projects = useFlowStore((state) => state.projects);
  const toggleSelectTask = useFlowStore((state) => state.toggleSelectTask);
  // See TaskCard: the store's `labels` is never populated, so this read from
  // the query is what makes the chips appear.
  const { data: allLabels = [] } = useLabels();
  const taskLabels = labelsForTask(allLabels, task);
  const project = projects.find((p) => p.id === task.projectId);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);

  const due = dueState(task.dueDate);

  // Shared by mouse click and Enter/Space keydown so the row opens the task
  // (or toggles selection with a modifier held) the same way for both input
  // methods - see the "Select task" checkbox below for the matching guard
  // that keeps its own activation from bubbling into this handler.
  const activateRow = (e: React.MouseEvent | React.KeyboardEvent) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey) {
      toggleSelectTask(task.id);
      onSelect?.(e);
    } else {
      openTask(String(task.id));
    }
  };

  const handleCheckbox = (e: React.MouseEvent) => {
    e.stopPropagation();
    toggleSelectTask(task.id);
    onSelect?.(e);
  };

  const handleContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const menuW = 160;
    const menuH = 120;
    const x = e.clientX + menuW > vw ? e.clientX - menuW : e.clientX;
    const y = e.clientY + menuH > vh ? e.clientY - menuH : e.clientY;
    setContextMenu({ x, y, taskId: task.id, projectId: task.projectId, taskTitle: task.title });
  };

  return (
    <>
      <div
        {...rowProps}
        onClick={activateRow}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            activateRow(e);
          }
        }}
        onContextMenu={handleContextMenu}
        role="button"
        tabIndex={0}
        aria-label={t('flowCommon.taskRow.openTask', {
          identifier: task.identifier,
          title: task.title,
        })}
        className={cn(
          'flow-focus group flex flex-wrap items-center gap-x-3 gap-y-1.5 px-4 py-2 md:flex-nowrap cursor-pointer transition-colors',
          'hover:bg-[var(--flow-hover)]'
        )}
        style={{
          borderBottom: '1px solid var(--flow-border)',
          background: selected ? 'var(--accent-muted)' : undefined,
        }}
      >
        {/* Checkbox, always visible when selected, appears on row hover otherwise.
            A phone has no hover, so there an unselected row leaves it out: unseen,
            it would take the taps meant to open the task. A selected one takes a
            44px tap, from the row's top edge down so none is meant for the row above.
            Its own click/keydown stop propagation so activating it never also
            triggers the row's activateRow (open task), and vice versa. */}
        <button
          type="button"
          onClick={handleCheckbox}
          onKeyDown={(e) => e.stopPropagation()}
          className={cn(
            'flow-focus shrink-0 h-4 w-4 rounded-sm border items-center justify-center transition-all',
            selected
              ? "relative flex min-h-0! opacity-100 after:absolute after:-inset-x-[15px] after:-top-2.5 after:h-11 after:content-[''] md:after:hidden"
              : 'hidden opacity-0 group-hover:opacity-100 md:flex'
          )}
          style={{
            borderColor: selected ? 'var(--accent)' : 'var(--flow-border)',
            background: selected ? 'var(--accent)' : 'transparent',
          }}
          aria-label={
            selected ? t('flowCommon.taskRow.deselectTask') : t('flowCommon.taskRow.selectTask')
          }
        >
          {selected && <Check size={9} color="var(--dash-on-accent)" strokeWidth={3} />}
        </button>
        <PriorityIcon priority={task.priority} />
        <span
          // Hidden below md. At 390px the row is priority glyph, identifier,
          // status, title, due date and avatar, and the identifier's fixed 64px
          // left the title showing "Chase…" and "Re: inv…". It repeats nothing
          // the reader needs to pick a task out of a list, so it is the part
          // that gives way (rtylr#1077). Measured on the captured 390px shot,
          // not reasoned about: every unit test on this row passed while the
          // screen was unusable.
          className="text-flow-meta font-mono w-[64px] shrink-0 hidden md:block"
          style={{ color: 'var(--flow-text-dim)' }}
        >
          {task.identifier}
        </span>
        <StatusIcon status={task.status} />
        <div className="flex-1 min-w-0">
          <p
            dir="auto"
            className="text-flow-body font-medium truncate text-left [[dir='rtl']_&]:text-right"
            style={{ color: 'var(--flow-text)' }}
          >
            {task.title}
          </p>
          {task.crmTask && (
            <div className="mt-0.5 flex min-w-0 flex-wrap items-center gap-x-1.5">
              <span
                className="text-flow-meta shrink-0 rounded-sm px-1.5 font-medium"
                style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-muted)' }}
              >
                {t('flow.crmFollowUp.label')}
              </span>
              <CrmRecordLink crmTask={task.crmTask} />
            </div>
          )}
          {task.waitingOn && (
            <p className="text-flow-meta mt-0.5 truncate" style={{ color: 'var(--flow-text-dim)' }}>
              {t('flow.taskDetail.waitingOn')} <bdi>{task.waitingOn}</bdi>
            </p>
          )}
        </div>
        {/* A second line on a phone. From md the wrapper is not a box, so these
            sit in the row itself. */}
        <div className="flex min-w-0 basis-full flex-wrap items-center gap-x-2 gap-y-1 md:contents">
          {(task.blockerCount ?? 0) > 0 && (
            <BlockedBadge taskId={String(task.id)} count={task.blockerCount ?? 0} />
          )}
          <ChecksDot state={task.prChecksState} />
          <ReleasedBadge
            version={task.releasedVersion}
            releasedAt={task.releasedAt}
            asVersion={task.releasedAsVersion}
          />
          <TaskTypeIcon type={task.taskType} />
          <EpicChip task={task} />
          {showProject && project && (
            <span
              dir="auto"
              className="text-flow-meta px-2 py-0.5 rounded-sm shrink-0 font-medium max-w-[10rem] truncate md:max-w-none"
              style={{
                background: withAlpha(project.color, 13),
                color: onTint(project.color),
              }}
            >
              {project.name}
            </span>
          )}
          <div className="contents items-center gap-1 overflow-hidden md:flex md:max-w-[200px] md:shrink-0">
            {taskLabels.slice(0, 3).map((l) => (
              <span
                key={l.id}
                className="inline-flex max-w-full items-center gap-0.5 rounded-full md:max-w-none"
                style={{
                  background: withAlpha(l.color, 10),
                  color: onTint(l.color),
                  border: `1px solid ${withAlpha(l.color, 20)}`,
                  padding: '1px 5px',
                  fontSize: 'var(--text-flow-meta)',
                }}
              >
                <span
                  className="h-1.5 w-1.5 rounded-full shrink-0"
                  style={{ background: l.color }}
                />
                <span dir="auto" className="truncate md:overflow-visible md:whitespace-normal">
                  {l.name}
                </span>
              </span>
            ))}
            {taskLabels.length > 3 && (
              <span
                className="text-flow-meta px-1 rounded-full shrink-0"
                style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-dim)' }}
              >
                +{taskLabels.length - 3}
              </span>
            )}
          </div>
          <div className="ms-auto flex items-center gap-2 md:contents">
            {task.dueDate && (
              <span
                className="text-flow-meta shrink-0 whitespace-nowrap text-end md:w-[64px] md:whitespace-normal"
                style={{
                  // Three states, not two, and none of them --flow-text-dim: that
                  // token measures 2.35:1 in both modes and globals.css says in as
                  // many words that it never carries text (rtylr#1077).
                  color:
                    due === 'late'
                      ? 'var(--flow-danger-fg)'
                      : due === 'today'
                        ? 'var(--flow-warn-fg)'
                        : 'var(--flow-text-muted)',
                }}
              >
                {formatDueDate(task.dueDate, t)}
              </span>
            )}
            <AssigneeAvatar
              name={task.assignee}
              initials={task.assigneeInitials}
              seed={task.assigneeId || undefined}
              size={20}
            />
          </div>
        </div>
      </div>

      {contextMenu && <TaskContextMenu menu={contextMenu} onClose={() => setContextMenu(null)} />}
    </>
  );
};

export default TaskRow;
