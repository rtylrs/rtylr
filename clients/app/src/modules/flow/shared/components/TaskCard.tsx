import React, { useState } from 'react';
import { useOpenTask } from '../lib/useOpenTask';
import { dueState } from '../lib/dateUtils';
import { motion } from 'motion/react';
import {
  Calendar,
  Clock,
  GitBranch,
  MessageSquare,
  Milestone,
  Paperclip,
  Timer,
} from 'lucide-react';
import { Task, useFlowStore } from '../stores/flowStore';
import { useLabels } from '../../features/tasks/useLabels';
import { useTranslation } from 'react-i18next';
import { labelsForTask } from '../lib/taskLabelUtils';
import { formatDueDate, cn } from '../lib/utils';
import PriorityIcon from './PriorityIcon';
import AssigneeAvatar from './AssigneeAvatar';
import LabelChip from './LabelChip';
import BlockedBadge from './BlockedBadge';
import ChecksDot from './ChecksDot';
import ReleasedBadge from './ReleasedBadge';
import EpicChip from './EpicChip';
import TaskTypeIcon from './TaskTypeIcon';
import { TaskContextMenu, ContextMenuState } from './TaskContextMenu';
import { withAlpha, onTint } from '../lib/colorUtils';
import { displayStatusName } from '../../features/projects/statusUtils';
import { DEFAULT_CARD_FIELDS, type CardFields } from '../../features/projects/boardViewSettings';
import { formatDuration } from '../lib/durationUtils';
import type { ApiLabel } from '../services/flowApi';

interface TaskCardProps {
  task: Task;
  skipMotion?: boolean;
  labels?: ApiLabel[];
  compact?: boolean;
  showProject?: boolean;
  selected?: boolean;
  onSelect?: () => void;
  /**
   * Board-only controls rendered in the header. The board also handles mouse
   * and pen drags from the card surface; the grip is kept for touch, where it
   * avoids fighting the board's horizontal and vertical scrolling.
   */
  controls?: React.ReactNode;
  /** True while this card is the one being dragged, so it reads as lifted. */
  dimmed?: boolean;
  onDragPointerDown?: (e: React.PointerEvent, taskId: string) => void;
  onDragPointerMove?: (e: React.PointerEvent) => void;
  onDragPointerEnd?: (e: React.PointerEvent) => boolean;
  /**
   * Which optional fields the card shows. Left out, the card shows what it
   * always has; the board passes the viewer's own choice.
   */
  fields?: CardFields;
  /** The task's cycle and milestone names, shown when those fields are on. */
  cycleName?: string;
  milestoneName?: string;
}

export const TaskCard: React.FC<TaskCardProps> = (props) =>
  props.labels ? <CardContent {...props} labels={props.labels} /> : <StandaloneCard {...props} />;

function StandaloneCard(props: TaskCardProps) {
  const { data: labels = [] } = useLabels();
  return <CardContent {...props} labels={labels} />;
}

const CardContent: React.FC<TaskCardProps & { labels: ApiLabel[] }> = ({
  task,
  skipMotion,
  labels,
  compact,
  showProject,
  selected,
  onSelect,
  controls,
  dimmed,
  onDragPointerDown,
  onDragPointerMove,
  onDragPointerEnd,
  fields = DEFAULT_CARD_FIELDS,
  cycleName,
  milestoneName,
}) => {
  const { t } = useTranslation();
  const openTask = useOpenTask();
  const taskLabels = fields.labels && task.labelIds?.length ? labelsForTask(labels, task) : [];
  const project = useFlowStore((state) =>
    showProject ? state.projects.find((p) => p.id === task.projectId) : undefined
  );
  const commentCount = task.commentCount ?? 0;
  const attachmentCount = task.attachmentCount ?? 0;
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const draggedRef = React.useRef(false);

  const due = dueState(task.dueDate);
  const estimateMinutes =
    fields.estimate && task.estimate != null && task.estimate > 0
      ? Math.round(task.estimate * 60)
      : 0;
  const planName = (fields.cycle && cycleName) || (fields.milestone && milestoneName);

  const handleContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const menuW = 160;
    const menuH = 120;
    const x = e.clientX + menuW > vw ? e.clientX - menuW : e.clientX;
    const y = e.clientY + menuH > vh ? e.clientY - menuH : e.clientY;
    setContextMenu({ x, y, taskId: task.id, projectId: task.projectId, taskTitle: task.title });
  };

  const Surface = skipMotion ? 'div' : motion.div;
  return (
    <>
      <Surface
        {...(skipMotion
          ? {}
          : {
              layout: true,
              initial: { opacity: 0, y: 8 },
              animate: { opacity: dimmed ? 0.5 : 1, y: 0 },
              exit: { opacity: 0, y: -8 },
              transition: { duration: 0.18 },
            })}
        onPointerDown={(e) => {
          if (!onDragPointerDown || e.button !== 0) return;
          const target = e.target;
          const dragHandle = target instanceof Element && target.closest('[data-flow-drag-handle]');
          if (e.pointerType === 'touch' && !dragHandle) return;
          if (
            target instanceof Element &&
            target.closest('button, a, input, select, textarea, [role="menuitem"]') &&
            !dragHandle
          ) {
            return;
          }
          draggedRef.current = false;
          onDragPointerDown(e, String(task.id));
        }}
        onPointerMove={onDragPointerMove}
        onPointerUp={(e) => {
          draggedRef.current = onDragPointerEnd?.(e) ?? false;
        }}
        onPointerCancel={(e) => {
          draggedRef.current = onDragPointerEnd?.(e) ?? false;
        }}
        onClick={(e) => {
          if (draggedRef.current) {
            draggedRef.current = false;
            e.preventDefault();
            return;
          }
          if (e.metaKey || e.ctrlKey) {
            onSelect?.();
          } else {
            openTask(String(task.id));
          }
        }}
        role="button"
        tabIndex={0}
        aria-label={t('flowCommon.taskRow.openTask', {
          identifier: task.identifier,
          title: task.title,
        })}
        onKeyDown={(e) => {
          if (e.target !== e.currentTarget || (e.key !== 'Enter' && e.key !== ' ')) return;
          e.preventDefault();
          if (e.metaKey || e.ctrlKey) onSelect?.();
          else openTask(String(task.id));
        }}
        onContextMenu={handleContextMenu}
        className={cn(
          'flow-focus select-none rounded-lg group relative',
          onDragPointerDown ? 'cursor-grab active:cursor-grabbing' : 'cursor-pointer',
          compact ? 'p-2.5' : 'p-3'
        )}
        style={{
          ...(skipMotion && dimmed ? { opacity: 0.5 } : {}),
          touchAction: 'auto',
          background: 'var(--flow-card)',
          border: selected ? '1px solid var(--accent)' : '1px solid var(--flow-border)',
          boxShadow: selected ? '0 0 0 3px var(--accent-muted)' : 'var(--flow-shadow-card)',
        }}
      >
        {/* Header row */}
        <div className="flex items-start justify-between gap-2 mb-2">
          <div className="flex min-w-0 items-center gap-2">
            {fields.priority && <PriorityIcon priority={task.priority} />}
            {fields.key && (
              <span
                className="text-flow-meta font-mono shrink-0"
                style={{ color: 'var(--flow-text-dim)' }}
              >
                {task.identifier}
              </span>
            )}
            {task.statusName && (
              <span
                className="min-w-0 max-w-[7rem] shrink-0 truncate rounded-sm px-1.5 py-0.5 text-flow-meta font-semibold"
                style={{
                  // See Calendar: the tone is set once and read back, which also
                  // makes it observable in tests.
                  ...(task.statusColor ? { ['--tone' as string]: task.statusColor } : {}),
                  background: task.statusColor
                    ? withAlpha('var(--tone)', 13)
                    : 'var(--accent-muted)',
                  color: task.statusColor ? onTint('var(--tone)') : 'var(--accent-on-muted)',
                }}
                title={displayStatusName(task.statusName, t)}
              >
                {displayStatusName(task.statusName, t)}
              </span>
            )}
            {fields.blocked && (task.blockerCount ?? 0) > 0 && (
              <BlockedBadge taskId={String(task.id)} count={task.blockerCount ?? 0} />
            )}
            <ChecksDot state={task.prChecksState} />
            <ReleasedBadge
              version={task.releasedVersion}
              releasedAt={task.releasedAt}
              asVersion={task.releasedAsVersion}
            />
          </div>
          {/* Hover, and focus-within so the keyboard path survives. The drag
              handle is aria-hidden and pointer-only, but MoveToColumnMenu is
              how a keyboard or single-pointer user moves a card, so it has to
              come back on focus rather than only on hover (rtylr#1078). */}
          <div className="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
            {controls}
          </div>
          {showProject && (project || task.projectName) && (
            <span
              className="min-w-0 max-w-[8rem] truncate rounded-sm px-1.5 py-0.5 text-flow-meta font-semibold"
              style={{
                // The optional chaining is why the rtylr#1246 sweep walked past
                // this one: the guard matched `color: project.color` and the
                // text here is `project?.color`.
                ...(project?.color ? { ['--tone' as string]: project.color } : {}),
                background: project?.color ? withAlpha('var(--tone)', 13) : 'var(--accent-muted)',
                color: project?.color ? onTint('var(--tone)') : 'var(--accent-on-muted)',
              }}
              title={project?.name ?? task.projectName}
            >
              {project?.name ?? task.projectName}
            </span>
          )}
        </div>

        {/* Title */}
        <p
          // Two lines, then an ellipsis. Unclamped, one long title made its card
          // several times the height of its neighbours and pushed the rest of
          // the column out of view (rtylr#1078, S-08). `title` carries the whole
          // string for anyone who needs it.
          className={cn(
            'font-medium leading-snug mb-2 line-clamp-2',
            compact ? 'text-flow-meta' : 'text-flow-body'
          )}
          style={{ color: 'var(--flow-text)' }}
          title={task.title}
        >
          {task.title}
        </p>

        {/* Epic: the one this task sits under, or "Epic" on an epic. */}
        {task.taskType && task.taskType !== 'task' && task.taskType !== 'epic' ? (
          <div className="flex items-center gap-1.5 mb-2 min-w-0">
            <TaskTypeIcon type={task.taskType} />
            <EpicChip task={task} />
          </div>
        ) : (
          <EpicChip task={task} className="mb-2" />
        )}

        {/* Labels */}
        {fields.labels && taskLabels.length > 0 && (
          <div className="flex flex-wrap gap-1 mb-2">
            {taskLabels.slice(0, 3).map((l) => (
              <LabelChip
                key={l.id}
                label={{ id: String(l.id), name: l.name, color: l.color }}
                small
              />
            ))}
          </div>
        )}

        {/* Cycle and milestone, only when the viewer turned them on. */}
        {planName && (
          <div className="mb-2 flex min-w-0 flex-wrap gap-x-2 gap-y-1">
            {fields.cycle && cycleName && (
              <span
                data-card-field="cycle"
                className="flex min-w-0 max-w-full items-center gap-1 text-flow-meta"
                style={{ color: 'var(--flow-text-muted)' }}
              >
                <Timer size={10} aria-hidden="true" className="shrink-0" />
                <span className="truncate">{cycleName}</span>
              </span>
            )}
            {fields.milestone && milestoneName && (
              <span
                data-card-field="milestone"
                className="flex min-w-0 max-w-full items-center gap-1 text-flow-meta"
                style={{ color: 'var(--flow-text-muted)' }}
              >
                <Milestone size={10} aria-hidden="true" className="shrink-0" />
                <span className="truncate">{milestoneName}</span>
              </span>
            )}
          </div>
        )}

        {/* Footer */}
        <div className="flex items-center justify-between mt-1">
          <div className="flex items-center gap-2">
            {fields.assignee && (
              <AssigneeAvatar
                name={task.assignee}
                initials={task.assigneeInitials}
                seed={task.assigneeId || undefined}
                size={18}
              />
            )}
            {fields.subtasks && task.subtaskCount > 0 && (
              <span
                className="flex items-center gap-0.5 text-flow-meta"
                style={{ color: 'var(--flow-text-dim)' }}
              >
                <GitBranch size={10} />
                {task.completedSubtasks ?? 0}/{task.subtaskCount}
              </span>
            )}
            {commentCount > 0 && (
              <span
                className="flex items-center gap-0.5 text-flow-meta"
                style={{ color: 'var(--flow-text-dim)' }}
              >
                <MessageSquare size={10} />
                {commentCount}
              </span>
            )}
            {attachmentCount > 0 && (
              <span
                className="flex items-center gap-0.5 text-flow-meta"
                style={{ color: 'var(--flow-text-dim)' }}
              >
                <Paperclip size={10} />
                {attachmentCount}
              </span>
            )}
            {estimateMinutes > 0 && (
              <span
                data-card-field="estimate"
                className="flex items-center gap-0.5 text-flow-meta"
                style={{ color: 'var(--flow-text-muted)' }}
                title={t('flow.taskDetail.estimate')}
              >
                <Clock size={10} aria-hidden="true" />
                {formatDuration(estimateMinutes)}
              </span>
            )}
          </div>

          {fields.dueDate && task.dueDate && (
            <span
              className="flex items-center gap-1 text-flow-meta"
              // The same three states as TaskRow. This card kept --flow-text-dim
              // when the row was fixed, and that token measures 2.35:1 in both
              // modes on a declaration that says it never carries text.
              style={{
                color:
                  due === 'late'
                    ? 'var(--flow-danger-fg)'
                    : due === 'today'
                      ? 'var(--flow-warn-fg)'
                      : 'var(--flow-text-muted)',
              }}
            >
              <Calendar size={10} />
              {formatDueDate(task.dueDate, t)}
            </span>
          )}
        </div>
      </Surface>

      {contextMenu && <TaskContextMenu menu={contextMenu} onClose={() => setContextMenu(null)} />}
    </>
  );
};

export default TaskCard;
