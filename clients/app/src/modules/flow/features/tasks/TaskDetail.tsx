import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { GuideMarker, type GuideTopicId } from '@voxire/guide';
import React, { useState } from 'react';
import { useOpenTask } from '../../shared/lib/useOpenTask';
import { useNavigate, useParams } from '@tanstack/react-router';
import { motion } from 'motion/react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import {
  ArrowLeft,
  Copy,
  CopyPlus,
  Tag,
  User as UserIcon,
  Calendar as CalendarIcon,
  Clock,
  Milestone as MilestoneIcon,
  Timer,
  Flag,
  CircleDot,
  Trash2,
  Archive,
  GitBranch,
  Plus,
  Link2,
  Gauge,
  Hash,
  Hourglass,
  Pin,
  Lightbulb,
  PartyPopper,
  UserPen,
  UserPlus,
  Printer,
  Handshake,
} from 'lucide-react';
import { HelmetContainer } from '@voxire/components';
import { useMediaQuery } from '@voxire/utils';

import { useTask } from './useTask';
import {
  useTasks,
  useUpdateTask,
  useDuplicateTask,
  useDeleteTask,
  useAddComment,
  useUpdateComment,
  useAddSubtask,
  useToggleSubtask,
  useTaskAttachments,
  useAddAttachment,
  useRemoveAttachment,
} from './useTasks';
import { useCycles } from '../cycles/useCycles';
import { useMilestones } from '../milestones/useMilestones';
import { apiTaskToTask } from '../../shared/lib/taskMapper';
import ConfirmDialog from '../../shared/components/ConfirmDialog';
import { useLabels, useSetTaskLabels } from './useLabels';
import LabelPicker from '../../shared/components/LabelPicker';
import { useCreateStatus, useProjectStatuses, useSetTaskStatus } from '../projects/useStatuses';
import { displayStatusName, insertionPlan, sortStatuses } from '../projects/statusUtils';
import NewStatusDialog from '../projects/components/NewStatusDialog';
import { useTaskActivity } from './useTaskActivity';
import { useTaskRealtime } from '../../shared/lib/useTaskRealtime';
import { useCurrentProject } from '../projects/useCurrentProject';
import { useApprovedLeaveInRange } from '../../shared/hooks/queries/useApprovedLeaveInRange';
import DescriptionEditor from './components/DescriptionEditor';
import TimePanel from './components/TimePanel';
import { useFlowStore, Attachment, Task } from '../../shared/stores/flowStore';
import type { ApiTask, ApiTaskDetail } from '../../shared/services/flowApi';
import { useUserStore } from '../../shared/stores/userStore';
import {
  useCanCreateTask,
  useCanEditTask,
  useCanDeleteResource,
} from '../../shared/lib/currentUser';
import Breadcrumbs from '../../shared/components/Breadcrumbs';
import CommentList from '../../shared/components/CommentList';
import CommentInput, { type MentionCandidate } from '../../shared/components/CommentInput';
import FollowButton from './components/FollowButton';
import { useMentionGroups } from './useTaskFollow';
import { useProjectMembers } from '../projects/useProjectMembers';
import SubtaskList from '../../shared/components/SubtaskList';
import AttachmentUpload from '../../shared/components/AttachmentUpload';
import AssigneeAvatar from '../../shared/components/AssigneeAvatar';
import FlowSelect from '../../shared/components/FlowSelect';
import CrmRecordLink from '../../shared/components/CrmRecordLink';
import { askFollowUpOutcome } from '../../shared/lib/crmTask';
import PriorityIcon from '../../shared/components/PriorityIcon';
import LabelChip from '../../shared/components/LabelChip';
import DueDatePicker from '../../shared/components/DueDatePicker';
import TaskTextField from '../../shared/components/TaskTextField';
import { getInitials } from '../../shared/lib/utils';
import { displayUserName } from '../../shared/lib/userDisplay';
import { priorityLabelKey } from '../../shared/lib/priorityLabels';
import { assigneeOptions } from '../../shared/lib/memberUtils';
import { displayDescription } from '../../shared/lib/stringUtils';
import EffortPicker from '../../shared/components/EffortPicker';
import { formatPoints, pointsOptions } from '../../shared/lib/storyPoints';
import { TASK_STATUSES, STATUS_LABEL_KEYS } from '../../shared/lib/constantsFlow';
import { withAlpha } from '../../shared/lib/colorUtils';
import { toLocalIso, todayIso } from '../../shared/lib/dateUtils';
import { hasQueryFailed } from '../../shared/lib/queryFailureUtils';
import { isNotOpenable } from '../../shared/lib/notOpenable';
import { ItemNotHere } from '../../shared/components/ItemNotHere';
import { ListLoadFailed } from '../../shared/components/ListLoadFailed';
import DevelopmentSection from './components/DevelopmentSection';
import { useIsDeveloperProject, useProjectPointsScale } from '../projects-v2/useDeveloperMode';
import { branchNameFor } from '../../shared/lib/taskTemplates';
import LinksSection from './components/LinksSection';
import RelationsSection from './components/RelationsSection';
import BlockedBadge from '../../shared/components/BlockedBadge';
import TaskCustomFields from './components/TaskCustomFields';
import TaskHierarchyFields from './components/TaskHierarchyFields';
import EpicProgressSection from './components/EpicProgressSection';
import { isEpic } from '../../shared/lib/taskHierarchy';
import TaskActivityTabs from './components/TaskActivityTabs';
import TaskPrintView from './components/TaskPrintView';
import { Movable, useMovablePlace } from './components/Movable';

// ── Helpers ──────────────────────────────────────────────────────────────────

function inferAttachmentMime(name: string): string {
  if (/\.(apng|avif|gif|jpe?g|png|svg|webp)$/i.test(name)) {
    return 'image/*';
  }
  return 'application/octet-stream';
}

/** Tailwind's `lg`: the fields sit beside the task from here, above its activity below. */
const BESIDE = '(min-width: 1024px)';

// ── Component ────────────────────────────────────────────────────────────────

/**
 * `taskId` overrides the route param, so the same component serves the
 * standalone `/flow/task/$id` page and the drawer that opens over a list
 * (rtylr#1079). The drawer knows which task it is showing; the page reads it
 * from the URL.
 */
const TaskDetail: React.FC<{ taskId?: string }> = ({ taskId }) => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const openTask = useOpenTask();
  const { id: routeId } = useParams({ strict: false });
  const id = taskId ?? routeId;
  const closeTask = () => {
    if (taskId) {
      void navigate({
        to: '.',
        search: (previous: Record<string, unknown>) => {
          const { openTask: _openTask, ...rest } = previous;
          return rest;
        },
      });
    } else {
      void navigate({ to: '/flow/my-issues' });
    }
  };
  useTaskRealtime(id);
  const taskQuery = useTask(id);
  const { data: taskData } = taskQuery;
  const taskLoadFailed = hasQueryFailed(taskQuery);
  const isLoading = taskQuery.isPending && !taskLoadFailed;
  const user = useUserStore((s) => s.user);
  // Read up here rather than below the isLoading early return: these gates are
  // hooks, so they have to run on every render, and they need the task's project.
  const detail = taskData as ApiTaskDetail | undefined;
  // The server's answer first: somebody given a CRM follow-up may edit it without
  // a role in its project.
  const roleCanEdit = useCanEditTask(detail?.task?.projectId);
  const canEdit = detail?.canEdit ?? roleCanEdit;
  // The project's statuses are its board columns; while they load (or for a
  // task whose project has none) the built-in statuses stand in.
  const { data: rawProjectStatuses = [] } = useProjectStatuses(detail?.task?.projectId ?? '');
  const projectStatuses = sortStatuses(rawProjectStatuses);
  const setTaskStatus = useSetTaskStatus();
  const createStatus = useCreateStatus(detail?.task?.projectId ?? '');
  const [newStatusOpen, setNewStatusOpen] = useState(false);
  // HR->FLOW-02 (#838): warn before assigning work into approved leave.
  // Window is today through the task's due date (or two weeks out when
  // undated). Hidden entirely when HR is absent or unreachable; assignment
  // itself is never blocked. Ranges are shown without names because leave
  // records key on HR employee ids — the hub-user mapping lands with #848.
  const warningFrom = todayIso();
  const warningTo = detail?.task?.dueDate || toLocalIso(new Date(Date.now() + 14 * 86_400_000));
  const { data: overlappingLeave } = useApprovedLeaveInRange(warningFrom, warningTo, canEdit);
  const canRemove = useCanDeleteResource(detail?.task?.projectId);
  const updateTaskMut = useUpdateTask();
  const deleteTaskMut = useDeleteTask();
  const addCommentMut = useAddComment();
  const updateCommentMut = useUpdateComment();
  const addSubtaskMut = useAddSubtask();
  const toggleSubtaskMut = useToggleSubtask();
  const deleteSubtaskMut = useDeleteTask('flowToasts.subtask.deleteFailed');
  const setTaskLabelsMut = useSetTaskLabels();

  const { data: taskActivityData = [] } = useTaskActivity(id ?? '');
  const taskAttachmentsQuery = useTaskAttachments(id !== undefined ? String(id) : undefined);
  const taskAttachmentData = taskAttachmentsQuery.data;
  const addAttachmentMut = useAddAttachment();
  const removeAttachmentMut = useRemoveAttachment();

  const taskProjectId = detail?.task?.projectId;
  const canAddTasks = useCanCreateTask(taskProjectId);
  const duplicateTask = useDuplicateTask();
  const isDeveloperProject = useIsDeveloperProject(taskProjectId);
  const pointsScale = useProjectPointsScale(taskProjectId);
  const { project: taskProject } = useCurrentProject(taskProjectId);
  const { data: projectMembers = [] } = useProjectMembers(taskProjectId);
  const { data: mentionGroups = [] } = useMentionGroups(id);
  const { data: allLabels = [] } = useLabels();
  // The parent crumb and the change parent picker choose among these.
  const tasksQuery = useTasks({});
  const allTasks = (tasksQuery.data ?? []).map(apiTaskToTask).filter((task) => !task.archived);
  const { data: cycles = [] } = useCycles(taskProjectId);
  const milestonesQuery = useMilestones(taskProjectId ?? '');
  const { data: milestones = [] } = milestonesQuery;
  const members = useFlowStore((state) => state.members);
  const projects = useFlowStore((state) => state.projects);

  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [printing, setPrinting] = useState(false);
  const fieldsBeside = useMediaQuery(BESIDE);
  // Turning a tablet moves the fields; what is being typed in them moves along.
  const fieldsPlace = useMovablePlace();

  const updateTask = (
    taskId: string,
    patch: Partial<Task>,
    options?: { onSuccess?: () => void }
  ) => {
    // Only pass options when there are some: `mutate(payload, undefined)` and
    // `mutate(payload)` behave identically, but they are not the same call, and
    // every existing caller here passes none.
    if (options) {
      updateTaskMut.mutate({ id: taskId, data: patch as Partial<ApiTask> }, options);
      return;
    }
    updateTaskMut.mutate({ id: taskId, data: patch as Partial<ApiTask> });
  };
  const addComment = (
    taskId: string,
    body: string,
    _author?: { id: string; name: string; initials: string }
  ) => {
    addCommentMut.mutate({ taskId, content: body });
  };
  const addSubtask = (taskId: string, title: string) => {
    addSubtaskMut.mutate({ taskId, title });
  };

  if (isLoading) {
    return (
      <div className="p-6 text-sm" style={{ color: 'var(--flow-text-dim)' }}>
        {t('flow.taskDetail.loading')}
      </div>
    );
  }

  const task = detail?.task;
  // Names by user id. The business team list needs the team-view permission,
  // so the project's own member list fills in for everyone else; without it a
  // comment read "Unknown" and an attachment named its uploader by raw id.
  const peopleNames: Record<string, string> = {};
  for (const member of projectMembers) {
    if (member.name) peopleNames[String(member.userId)] = member.name;
  }
  for (const member of members) {
    if (member.name) peopleNames[String(member.id)] = member.name;
  }
  const currentUserId = user?.id === undefined ? undefined : String(user.id);
  // The signed-in person is not always on either list (no team-view access,
  // not a project member yet), yet they are often the reporter.
  const currentUserName = displayUserName(user);
  if (currentUserId !== undefined && currentUserName && !peopleNames[currentUserId]) {
    peopleNames[currentUserId] = currentUserName;
  }
  // The people a comment here can mention: the project's members, who are the
  // ones the server notifies when their name follows an "@".
  const mentionCandidates: MentionCandidate[] = projectMembers
    .filter((member) => member.name && String(member.userId) !== currentUserId)
    .map((member) => ({
      id: String(member.userId),
      name: member.name,
      initials: getInitials(member.name),
    }))
    .sort((a, b) => a.name.localeCompare(b.name));
  // @project and the workspace's groups reach several people at once, so the
  // comment box shows them with a head count and says how many will hear.
  const groupCandidates: MentionCandidate[] = [
    ...(mentionCandidates.length > 0
      ? [{ id: 'group:project', name: 'project', initials: '', people: mentionCandidates.length }]
      : []),
    ...mentionGroups
      .filter((g) => g.name && g.name.toLocaleLowerCase() !== 'project')
      .map((g) => ({ id: `group:${g.name}`, name: g.name, initials: '', people: g.people })),
  ];
  const commentCandidates = [...mentionCandidates, ...groupCandidates];
  const taskComments = (detail?.comments ?? []).map((c) => {
    const authorName =
      c.actorName?.trim() || peopleNames[String(c.userId)] || t('flow.time.unknownAuthor');
    return {
      id: c.id,
      taskId: c.taskId,
      authorId: c.userId,
      author: authorName,
      authorInitials: c.actorInitials || getInitials(authorName),
      body: c.content,
      createdAt: c.createdAt,
      edited: c.isEdited,
    };
  });

  const taskSubtasks = (detail?.subtasks ?? []).map((s) => ({
    id: s.id,
    taskId: task?.id ?? '',
    title: s.title,
    completed: s.status === 'done',
  }));

  const toggleSubtask = (subtaskId: string) => {
    const raw = detail?.subtasks?.find((s) => s.id === subtaskId);
    toggleSubtaskMut.mutate({ id: subtaskId, completed: raw?.status === 'done' });
  };

  // Refused or gone, even if it was open a moment ago: a failed refetch keeps
  // the old data, which this person may no longer see.
  const closed = taskLoadFailed && isNotOpenable(taskQuery.error);
  // A failed request leaves `task` undefined exactly as a deleted one does,
  // so a 500 used to report the task as gone.
  if (taskLoadFailed && !closed) {
    return <ListLoadFailed onRetry={() => void taskQuery.refetch()} />;
  }

  if (!task || closed) return <ItemNotHere item="task" id={id} />;

  const mappedTask = apiTaskToTask(task);
  const { assignee, assigneeInitials } = mappedTask;
  const taskIsEpic = isEpic(mappedTask);
  // Reporter comes as an id on the task. It resolves through the same people
  // map comments use, so it costs no request of its own.
  const reporterId = task.reporterId && task.reporterId !== '0' ? String(task.reporterId) : '';
  const reporterName = reporterId ? (peopleNames[reporterId] ?? t('flow.time.unknownAuthor')) : '';
  // Hidden rather than disabled: it is a shortcut, and to a viewer, or to the
  // person already assigned, it has nothing to offer.
  const canAssignToMe =
    canEdit && currentUserId !== undefined && String(task.assigneeId ?? '') !== currentUserId;
  const assignToMe = (): void => {
    if (currentUserId === undefined) return;
    updateTask(task.id, {
      assigneeId: currentUserId,
      assignee: currentUserName,
      assigneeInitials: getInitials(currentUserName),
    });
  };
  const project = taskProject ?? projects.find((p) => p.id === task.projectId);
  // In the drawer a crumb swaps which task the drawer shows; on the standalone
  // page it navigates, the same as following a dependency.
  const goToTask = (targetId: string): void => {
    if (taskId !== undefined) {
      openTask(targetId);
      return;
    }
    void navigate({ to: '/flow/task/$id', params: { id: targetId } });
  };
  // Project / Epic / Task / Subtask. A subtask's epic is its parent's.
  const parentTask = mappedTask.parentId
    ? allTasks.find((other) => other.id === mappedTask.parentId)
    : undefined;
  const hierarchyCrumbs = [
    ...(mappedTask.epicId
      ? [
          {
            label: mappedTask.epicTitle ?? mappedTask.epicId,
            color: mappedTask.epicColor,
            onClick: () => goToTask(mappedTask.epicId ?? ''),
          },
        ]
      : []),
    ...(mappedTask.parentId
      ? [
          {
            label: parentTask?.identifier ?? `T-${mappedTask.parentId}`,
            onClick: () => goToTask(mappedTask.parentId ?? ''),
          },
        ]
      : []),
  ];
  // Deleting an epic keeps its tasks, which the confirmation says in numbers.
  const epicChildCount = taskIsEpic ? (detail?.subtasks ?? []).length : 0;
  const apiAttachments: Attachment[] = (taskAttachmentData?.attachments ?? []).map(
    (attachment) => ({
      id: String(attachment.id),
      taskId: String(attachment.taskId),
      name: attachment.name,
      size: attachment.size,
      url: attachment.url,
      uploadedBy: String(attachment.uploadedBy),
      uploadedAt: attachment.createdAt,
      mime: inferAttachmentMime(attachment.name),
    })
  );
  const taskAttachments = apiAttachments;

  // Labels may arrive as label_ids (snake_case from API before normalization)
  // or labels (post-mapping). Accept either shape.
  const taskWithLabelIds = task as Task & { label_ids?: number[] };
  const rawLabels = taskWithLabelIds.label_ids ?? task.labels ?? [];
  // Compare as strings. `ApiLabel` declares `id: number`, but `useLabels` casts
  // the response rather than converting it, so at runtime the id is the int64
  // wire string. Coercing the task's ids to numbers and testing them against
  // that string with Array.includes never matched, so an attached label saved
  // correctly and then never displayed.
  const taskLabelIds: string[] = rawLabels.map((l) => String(l));
  const taskLabels = allLabels.filter((l) => taskLabelIds.includes(String(l.id)));

  // Open cycles take tasks. A completed cycle stays listed only while it is
  // the one this task was finished in, so the field can still name it.
  const currentCycle = cycles.find((c) => c.id === task.cycleId);
  const openCycles = cycles.filter((c) => c.status !== 'completed');
  const cycleOptions =
    openCycles.length === 0 && !currentCycle
      ? []
      : [
          { value: '', label: t('flow.taskDetail.noCycle') },
          ...openCycles.map((c) => ({ value: c.id, label: c.name })),
          ...(currentCycle?.status === 'completed'
            ? [{ value: currentCycle.id, label: currentCycle.name }]
            : []),
        ];
  const milestone = milestones.find((m) => m.id === task.milestoneId);

  // Totals and the entry list now live in TimePanel, which reads the time-log
  // query itself. The old store fallback went with them: it only ever applied
  // while the query was still in flight, and TimePanel has a loading state.
  const estimatedHours = task.estimatedHours ?? task.estimate ?? null;

  const priorities: Task['priority'][] = ['urgent', 'high', 'medium', 'low', 'no_priority'];
  const statuses = TASK_STATUSES;
  const currentStatusId = String(task.statusId || task.sectionId || '');
  const celebrate = (): void => {
    toast.success(t('flowToasts.task.niceWork'), {
      description: t('flow.taskDetail.taskMarkedComplete'),
      icon: <PartyPopper size={16} />,
    });
    askFollowUpOutcome(task.crmTask);
  };
  // A status made from the task panel is an in-flight state, appended at the end.
  const createAndApplyStatus = (name: string): void => {
    createStatus.mutate(
      { name, bucket: 'active', ...insertionPlan(projectStatuses, projectStatuses.length) },
      {
        onSuccess: (created) => {
          setNewStatusOpen(false);
          if (created?.id) setTaskStatus.mutate({ taskId: task.id, statusId: String(created.id) });
        },
      }
    );
  };

  // Handle set labels via new API
  const handleToggleLabel = (labelId: number) => {
    const current: number[] = taskLabelIds.map((id) => Number(id));
    const next = current.includes(labelId)
      ? current.filter((id) => id !== labelId)
      : [...current, labelId];
    setTaskLabelsMut.mutate({ task_id: Number(task.id), label_ids: next });
  };

  return (
    <div className="flow-task-detail flex h-full min-h-0 flex-col overflow-y-auto lg:flex-row lg:overflow-hidden">
      <HelmetContainer title={task.title} />
      {/* shrink-0 below lg: this column is the whole scrolling page there, and
          shares the row with the fields only from lg up. */}
      <div className="flex min-h-0 w-full min-w-0 shrink-0 flex-col lg:min-h-0 lg:flex-1 lg:overflow-hidden">
        <div
          className="flow-task-detail-toolbar flex shrink-0 flex-wrap items-center justify-between gap-x-2 gap-y-1 px-4 py-1 sm:flex-nowrap sm:px-6 sm:py-3"
          style={{ borderBottom: '1px solid var(--flow-border)' }}
        >
          <div className="flex min-w-0 basis-full items-center gap-1 sm:basis-auto sm:gap-3">
            <button
              type="button"
              onClick={() => closeTask()}
              aria-label={t('flowCommon.back')}
              className="-ms-3 h-[44px] w-[44px] shrink-0 rounded-sm flex items-center justify-center hover:bg-[var(--flow-hover)] sm:ms-0 sm:h-6 sm:w-6 sm:shrink"
              style={{ color: 'var(--flow-text-muted)' }}
            >
              <ArrowLeft size={13} className="flow-directional-icon" />
            </button>
            <Breadcrumbs
              items={[
                {
                  label: project?.name || task.projectName || t('flow.taskDetail.project'),
                  to: `/flow/p/${task.projectId}`,
                },
                ...hierarchyCrumbs,
                { label: task.identifier ?? task.id },
              ]}
            />
          </div>
          <div className="-mx-3 flex basis-[calc(100%+1.5rem)] flex-wrap items-center justify-end sm:mx-0 sm:shrink-0 sm:basis-auto sm:flex-nowrap sm:gap-1">
            {canAssignToMe && (
              <button
                type="button"
                onClick={assignToMe}
                disabled={updateTaskMut.isPending}
                className="flex h-[44px] min-w-[44px] items-center justify-center gap-1 rounded-sm px-2 text-flow-meta hover:bg-[var(--flow-hover)] disabled:opacity-40 sm:h-7 sm:min-w-0"
                style={{ color: 'var(--flow-text-muted)' }}
                title={t('flow.taskDetail.assignToMe')}
                aria-label={t('flow.taskDetail.assignToMe')}
              >
                <UserPlus size={11} aria-hidden="true" />
                <span className="hidden sm:inline">{t('flow.taskDetail.assignToMe')}</span>
              </button>
            )}
            <button
              type="button"
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(task.identifier ?? task.id);
                  toast.success(t('flowToasts.task.copied', { id: task.identifier ?? task.id }));
                } catch {
                  toast.error(t('common.copyFailed'));
                }
              }}
              className="flex h-[44px] min-w-[44px] items-center justify-center gap-1 rounded-sm px-2 text-flow-meta hover:bg-[var(--flow-hover)] sm:h-7 sm:min-w-0"
              style={{ color: 'var(--flow-text-muted)' }}
              title={t('flow.taskDetail.copyId')}
            >
              <Copy size={11} />
              <span className="hidden sm:inline">{t('flow.taskDetail.copyId')}</span>
            </button>
            {canAddTasks && !task.crmTask && (
              <button
                type="button"
                disabled={duplicateTask.isPending}
                onClick={() =>
                  duplicateTask.mutate(
                    {
                      id: task.id,
                      title: t('flow.taskDetail.duplicateTitle', { title: task.title }),
                    },
                    {
                      onSuccess: ({ task: copy }) => {
                        toast.success(
                          t('flowToasts.task.duplicated', { id: copy.identifier ?? copy.id })
                        );
                        openTask(String(copy.id));
                      },
                    }
                  )
                }
                className="flex h-[44px] min-w-[44px] items-center justify-center gap-1 rounded-sm px-2 text-flow-meta hover:bg-[var(--flow-hover)] disabled:opacity-40 sm:h-7 sm:min-w-0"
                style={{ color: 'var(--flow-text-muted)' }}
                title={t('flow.taskDetail.duplicateHint')}
              >
                <CopyPlus size={11} aria-hidden="true" />
                <span className="hidden sm:inline">{t('flow.taskDetail.duplicate')}</span>
              </button>
            )}
            <FollowButton taskId={String(task.id)} />
            <button
              type="button"
              onClick={() => setPrinting(true)}
              disabled={printing}
              // Not on phones: the header is full there, the task key was
              // squeezed to one letter, and printing from a phone is rare.
              className="hidden h-7 w-7 rounded-sm items-center justify-center hover:bg-[var(--flow-hover)] disabled:opacity-40 sm:flex"
              style={{ color: 'var(--flow-text-muted)' }}
              title={t('flow.taskDetail.print.action')}
              aria-label={t('flow.taskDetail.print.action')}
            >
              <Printer size={12} aria-hidden="true" />
            </button>
            <button
              type="button"
              onClick={() => {
                updateTaskMut.mutate(
                  { id: task.id, data: { archived: true } },
                  {
                    onSuccess: () => {
                      toast.success(t('flowToasts.task.archived'));
                      closeTask();
                    },
                  }
                );
              }}
              className="h-[44px] w-[44px] rounded-sm flex items-center justify-center hover:bg-[var(--flow-hover)] disabled:opacity-40 sm:h-7 sm:w-7"
              style={{ color: 'var(--flow-text-muted)' }}
              title={!canEdit ? t('flowCommon.readOnlyAccess') : t('flow.taskDetail.archive')}
              aria-label={!canEdit ? t('flowCommon.readOnlyAccess') : t('flow.taskDetail.archive')}
              disabled={updateTaskMut.isPending || !canEdit}
            >
              <Archive size={12} />
            </button>
            <button
              type="button"
              onClick={() => setConfirmingDelete(true)}
              className="h-[44px] w-[44px] rounded-sm flex items-center justify-center hover:bg-[var(--flow-hover)] disabled:opacity-40 sm:h-7 sm:w-7"
              style={{ color: 'var(--flow-danger-fg)' }}
              title={!canRemove ? t('flowCommon.deleteRestricted') : t('flow.taskDetail.delete')}
              aria-label={
                !canRemove ? t('flowCommon.deleteRestricted') : t('flow.taskDetail.delete')
              }
              disabled={deleteTaskMut.isPending || !canRemove}
            >
              <Trash2 size={12} />
            </button>
          </div>
        </div>

        {!canEdit && (
          <div
            className="px-4 py-2 text-flow-meta sm:px-6"
            style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-dim)' }}
          >
            {t('flowCommon.readOnlyAccess')}
          </div>
        )}

        <motion.div
          initial={{ opacity: 0, y: 6 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.18 }}
          className="min-h-0 flex-1 overflow-y-auto lg:min-h-0"
        >
          <div className="flow-task-detail-body max-w-3xl mx-auto px-4 py-6 sm:px-8 sm:py-8">
            <BlockedBadge taskId={String(task.id)} />
            {/* Title */}
            <GuideBeside guide="flow.task" className="items-start gap-4 pe-3.5 pt-3.5">
              <TaskTextField
                aria-label={t('flow.taskDetail.taskTitle')}
                key={`${task.id}-title`}
                wrap
                value={task.title}
                required
                onSave={(title) => updateTask(task.id, { title })}
                disabled={!canEdit}
                // 20px at every width. S-12 asks for 20px; `sm:text-2xl` took it
                // to 24 on desktop, and the review measured 30px before that.
                className="w-full bg-transparent font-bold mb-4 text-xl resize-none disabled:opacity-70"
                style={{
                  color: 'var(--flow-text)',
                }}
              />
            </GuideBeside>
            {/* Description */}
            <DescriptionEditor
              key={`${task.id}-description`}
              value={displayDescription(task.description)}
              onSave={(description) => updateTask(task.id, { description })}
              placeholder={t('flow.taskDetail.descriptionPlaceholder')}
              disabled={!canEdit}
            />

            {taskIsEpic && task.projectId && (
              <EpicProgressSection epicId={String(task.id)} projectId={String(task.projectId)} />
            )}

            {/* Subtasks, or on an epic the tasks under it */}
            <section className="mb-8">
              <div className="flex items-center gap-2 mb-3">
                <GitBranch size={12} style={{ color: 'var(--flow-text-muted)' }} />
                <h3
                  className="text-flow-meta font-semibold uppercase tracking-wider"
                  style={{ color: 'var(--flow-text-muted)' }}
                >
                  {taskIsEpic ? t('flow.epics.tasksInEpic') : t('flow.taskDetail.subtasks')}
                </h3>
              </div>
              <SubtaskList
                subtasks={taskSubtasks}
                onToggle={toggleSubtask}
                onAdd={(title) => addSubtask(task.id, title)}
                onOpen={openTask}
                onRename={(id, title) => updateTask(id, { title })}
                onDelete={(id) =>
                  deleteSubtaskMut.mutate(id, {
                    onSuccess: () => toast.success(t('flowToasts.subtask.deleted')),
                  })
                }
                disabled={!canEdit}
                canAdd={canAddTasks}
              />
            </section>

            {isDeveloperProject && (
              <DevelopmentSection
                taskId={task.id}
                typeLabel={t(`flow.taskType.${task.taskType ?? 'task'}`)}
                branchName={branchNameFor(task)}
                points={task.storyPoints ? formatPoints(task.storyPoints, pointsScale) : undefined}
                released={{
                  version: task.releasedVersion,
                  at: task.releasedAt,
                  asVersion: task.releasedAsVersion,
                }}
              />
            )}

            <section className="mb-8">
              <h3
                className="text-flow-meta font-semibold uppercase tracking-wider mb-3"
                style={{ color: 'var(--flow-text-muted)' }}
              >
                {t('flow.taskDetail.attachments')}
              </h3>
              <AttachmentUpload
                attachments={taskAttachments}
                loadFailed={hasQueryFailed(taskAttachmentsQuery)}
                peopleNames={peopleNames}
                // Matches the server: your own uploads, or anyone's as a
                // project admin.
                canRemove={(attachment) =>
                  canRemove || String(attachment.uploadedBy) === currentUserId
                }
                onAdd={async (name, size, mime, url) => {
                  await addAttachmentMut.mutateAsync({
                    taskId: String(task.id),
                    name,
                    size,
                    mime,
                    url,
                  });
                }}
                onRemove={(attachmentId) =>
                  removeAttachmentMut.mutate({ taskId: task.id, attachmentId })
                }
                disabled={!canEdit}
              />
            </section>

            <LinksSection taskId={task.id} canEdit={canEdit} peopleNames={peopleNames} />

            {!fieldsBeside && (
              <aside
                ref={fieldsPlace.slot}
                className="flow-task-detail-properties mb-8 rounded-lg border border-[var(--flow-border)] p-5"
                style={{ background: 'var(--flow-surface)' }}
              />
            )}

            <TaskActivityTabs
              taskId={task.id}
              projectId={task.projectId}
              currentUserId={currentUserId}
              comments={taskComments}
              activity={taskActivityData}
              peopleNames={peopleNames}
              renderComments={(comments) => (
                <CommentList
                  comments={comments}
                  currentUserId={currentUserId}
                  mentionCandidates={mentionCandidates}
                  mentionNames={Object.values(peopleNames)}
                  onEdit={
                    canEdit
                      ? (commentId, body) =>
                          updateCommentMut.mutate({ id: commentId, content: body })
                      : undefined
                  }
                />
              )}
              composer={
                <CommentInput
                  mentionCandidates={commentCandidates}
                  onSubmit={(body) =>
                    addComment(
                      task.id,
                      body,
                      user
                        ? {
                            id: String(user.id ?? ''),
                            name: user.fullName ?? '',
                            initials: getInitials(user.fullName ?? ''),
                          }
                        : {
                            id: 'local',
                            name: t('flow.taskDetail.you'),
                            initials: getInitials(t('flow.taskDetail.you')),
                          }
                    )
                  }
                  disabled={!canEdit}
                />
              }
            />
          </div>
        </motion.div>
      </div>

      {fieldsBeside && (
        <aside
          ref={fieldsPlace.slot}
          className="flow-task-detail-properties w-[256px] shrink-0 overflow-y-auto border-s border-[var(--flow-border)] px-5 py-6"
          style={{ background: 'var(--flow-surface)' }}
        />
      )}
      <Movable place={fieldsPlace}>
        <TaskHierarchyFields
          task={mappedTask}
          allTasks={allTasks}
          canEdit={canEdit}
          Field={DetailField}
        />

        <DetailField icon={CircleDot} label={t('flow.taskDetail.status')}>
          {projectStatuses.length > 0 ? (
            <FlowSelect
              label={t('flow.taskDetail.status')}
              value={currentStatusId}
              options={projectStatuses.map((s) => ({
                value: s.id,
                label: displayStatusName(s.name, t),
                icon: (
                  <span
                    aria-hidden="true"
                    className="h-2 w-2 shrink-0 rounded-full"
                    style={{ background: s.color }}
                  />
                ),
              }))}
              onChange={(value) => {
                const next = projectStatuses.find((s) => s.id === value);
                const current = projectStatuses.find((s) => s.id === currentStatusId);
                // Celebrate only once the server has the change; see below.
                const justCompleted = next?.bucket === 'done' && current?.bucket !== 'done';
                setTaskStatus.mutate(
                  { taskId: task.id, statusId: value },
                  justCompleted ? { onSuccess: celebrate } : undefined
                );
              }}
              disabled={!canEdit}
              action={
                canEdit && canRemove
                  ? {
                      label: t('flow.status.newStatusAction'),
                      icon: <Plus size={13} aria-hidden="true" className="shrink-0" />,
                      onSelect: () => setNewStatusOpen(true),
                    }
                  : undefined
              }
            />
          ) : (
            <FlowSelect
              label={t('flow.taskDetail.status')}
              value={task.status}
              options={statuses.map((s) => ({ value: s, label: t(STATUS_LABEL_KEYS[s]) }))}
              onChange={(value) => {
                const next = value as Task['status'];
                // The celebration belongs on the mutation's success path. Firing
                // it here showed "Nice work!" next to "Failed to update task"
                // while the status reverted and nothing was saved.
                const justCompleted = next === 'done' && task.status !== 'done';
                updateTask(
                  task.id,
                  { status: next },
                  justCompleted ? { onSuccess: celebrate } : undefined
                );
              }}
              disabled={!canEdit}
            />
          )}
        </DetailField>

        {task.crmTask?.recordId && (
          <DetailField
            icon={Handshake}
            label={t(`flow.crmFollowUp.${task.crmTask.recordKind === 'deal' ? 'deal' : 'lead'}`)}
          >
            <CrmRecordLink crmTask={task.crmTask} />
            {task.crmTask.type === 'call' && (
              <GuideMarker topic="flow.task.call" className="mx-4 my-3.5" />
            )}
          </DetailField>
        )}

        <DetailField icon={Flag} label={t('flow.taskDetail.priority')}>
          <FlowSelect
            label={t('flow.taskDetail.priority')}
            value={task.priority}
            options={priorities.map((p) => ({
              value: p,
              label: p === 'no_priority' ? t('flow.taskDetail.noPriority') : t(`flowPriority.${p}`),
              icon: (
                <span aria-hidden="true">
                  <PriorityIcon priority={p} />
                </span>
              ),
            }))}
            onChange={(value) => updateTask(task.id, { priority: value as Task['priority'] })}
            disabled={!canEdit}
          />
        </DetailField>

        <DetailField icon={UserIcon} label={t('flow.taskDetail.assignee')}>
          <FlowSelect
            label={t('flow.taskDetail.assignee')}
            value={task.assigneeId ? String(task.assigneeId) : ''}
            leading={
              <AssigneeAvatar
                name={assignee}
                initials={assigneeInitials}
                seed={task.assigneeId ? String(task.assigneeId) : undefined}
                size={18}
              />
            }
            options={assigneeOptions(
              members,
              { id: task.assigneeId ? String(task.assigneeId) : '', name: assignee },
              t('flow.quickCreate.unassigned')
            ).map((option) => ({ value: option.id, label: option.name }))}
            onChange={(value) => {
              const m = members.find((m) => String(m.id) === value);
              updateTask(task.id, {
                assigneeId: m?.id ?? '',
                assignee: m?.name ?? '',
                assigneeInitials: m?.initials ?? '',
              });
            }}
            disabled={!canEdit}
          />
        </DetailField>

        {reporterId && (
          <DetailField icon={UserPen} label={t('flow.taskDetail.reporter')}>
            <div className="flex min-w-0 items-center gap-2">
              <AssigneeAvatar
                name={reporterName}
                initials={getInitials(reporterName)}
                seed={reporterId}
                size={18}
              />
              <span
                dir="auto"
                className="truncate text-flow-meta"
                style={{ color: 'var(--flow-text)' }}
              >
                {reporterName}
              </span>
            </div>
          </DetailField>
        )}

        {overlappingLeave && overlappingLeave.length > 0 && (
          <div
            role="status"
            style={{
              margin: '-6px 0 8px',
              padding: '6px 10px',
              borderRadius: 'var(--radius-md)',
              background: 'var(--flow-status-pending-bg)',
              color: 'var(--flow-text)',
              fontSize: 'var(--text-flow-meta)',
            }}
          >
            {t('flow.taskDetail.leaveOverlap', { count: overlappingLeave.length })}{' '}
            <span style={{ color: 'var(--hub-text-dim)' }}>
              {overlappingLeave
                .slice(0, 3)
                .map((l) => `${l.startDate ?? '?'} → ${l.endDate ?? '?'}`)
                .join(', ')}
            </span>
          </div>
        )}

        <DetailField icon={CalendarIcon} label={t('flow.taskDetail.startDate')}>
          <DueDatePicker
            value={task.startDate}
            onChange={(d) => updateTask(task.id, { startDate: d })}
            disabled={!canEdit}
            label={t('flow.taskDetail.startDate')}
            showOverdue={false}
          />
        </DetailField>

        <DetailField icon={CalendarIcon} label={t('flow.taskDetail.dueDate')}>
          <DueDatePicker
            value={task.dueDate}
            onChange={(d) => updateTask(task.id, { dueDate: d })}
            disabled={!canEdit}
          />
        </DetailField>

        <DetailField icon={Clock} guide="flow.task.estimate" label={t('flow.taskDetail.estimate')}>
          <TaskTextField
            type="number"
            min={0}
            step="any"
            value={estimatedHours == null ? '' : String(estimatedHours)}
            onSave={(value) => {
              const estimate = Number(value);
              if (Number.isFinite(estimate) && estimate >= 0) updateTask(task.id, { estimate });
            }}
            placeholder={t('flow.taskDetail.hours')}
            disabled={!canEdit}
            className="bg-transparent text-flow-meta w-full disabled:opacity-70"
            style={{ color: 'var(--flow-text)' }}
          />
        </DetailField>

        <TimePanel
          taskId={task.id}
          estimateHours={estimatedHours}
          canLog={canEdit}
          canLogForOthers={false}
          canDelete={canRemove}
          currentUserId={user?.id === undefined ? null : String(user.id)}
        />

        <DetailField icon={Gauge} label={t('flow.taskDetail.effort')}>
          <EffortPicker
            value={task.effortMinutes}
            onChange={(m) =>
              updateTaskMut.mutateAsync({
                id: task.id,
                data: m == null ? { effortMinutes: 0, estimate: 0 } : { effortMinutes: m },
              })
            }
            disabled={!canEdit}
            disabledTitle={t('flowCommon.readOnlyAccess')}
          />
        </DetailField>

        {isDeveloperProject && (
          <DetailField icon={Hash} label={t('flow.taskDetail.points')}>
            <div
              className="flex flex-wrap gap-1"
              role="group"
              aria-label={t('flow.taskDetail.points')}
            >
              <button
                type="button"
                onClick={() => updateTask(task.id, { storyPoints: 0 })}
                disabled={!canEdit}
                aria-pressed={!task.storyPoints}
                className="text-flow-meta px-2 py-1 rounded-md disabled:opacity-40"
                style={{
                  background: !task.storyPoints ? 'var(--flow-hover)' : 'transparent',
                  color: 'var(--flow-text-muted)',
                  border: '1px solid var(--flow-border)',
                }}
              >
                {t('flow.taskDetail.noPoints')}
              </button>
              {pointsOptions(pointsScale).map((p) => (
                <button
                  key={p}
                  type="button"
                  onClick={() => updateTask(task.id, { storyPoints: p })}
                  disabled={!canEdit}
                  aria-pressed={task.storyPoints === p}
                  className="text-flow-meta px-2 py-1 rounded-md transition-colors disabled:opacity-40"
                  style={{
                    background: task.storyPoints === p ? 'var(--accent-muted)' : 'transparent',
                    color: 'var(--flow-text)',
                    border:
                      task.storyPoints === p
                        ? `1px solid ${withAlpha('var(--accent)', 40)}`
                        : '1px solid var(--flow-border)',
                  }}
                  title={!canEdit ? t('flowCommon.readOnlyAccess') : undefined}
                >
                  {formatPoints(p, pointsScale)}
                </button>
              ))}
            </div>
          </DetailField>
        )}

        <DetailField icon={Hourglass} label={t('flow.taskDetail.waitingOn')}>
          <TaskTextField
            key={`${task.id}-waiting`}
            value={task.waitingOn || ''}
            onSave={(waitingOn) => updateTask(task.id, { waitingOn })}
            placeholder={t('flow.taskDetail.waitingPlaceholder')}
            disabled={!canEdit}
            className="bg-transparent text-flow-meta w-full placeholder:opacity-50 disabled:opacity-70"
            style={{ color: 'var(--flow-text)' }}
          />
        </DetailField>

        <DetailField icon={Lightbulb} label={t('flow.taskDetail.decision')}>
          <TaskTextField
            key={`${task.id}-decision`}
            multiline
            value={task.decisionNote || ''}
            onSave={(decisionNote) => updateTask(task.id, { decisionNote })}
            placeholder={t('flow.taskDetail.decisionPlaceholder')}
            rows={2}
            disabled={!canEdit}
            className="w-full bg-transparent text-flow-meta resize-none placeholder:opacity-50 rounded-md px-2 py-1.5 disabled:opacity-70"
            style={{ border: '1px solid var(--flow-border)', color: 'var(--flow-text)' }}
          />
        </DetailField>

        <DetailField icon={Pin} guide="flow.task.pin" label={t('flow.taskDetail.today')}>
          <button
            type="button"
            onClick={() => updateTask(task.id, { focusPin: !task.focusPin })}
            disabled={!canEdit}
            title={!canEdit ? t('flowCommon.readOnlyAccess') : undefined}
            className="text-flow-meta px-2.5 py-1.5 rounded-md w-full text-start transition-colors disabled:opacity-60"
            style={{
              background: task.focusPin ? 'var(--accent-muted)' : 'var(--flow-hover)',
              color: 'var(--flow-text)',
              border: task.focusPin
                ? `1px solid ${withAlpha('var(--accent)', 33)}`
                : '1px solid transparent',
            }}
          >
            {task.focusPin ? t('flow.taskDetail.pinnedToToday') : t('flow.taskDetail.pinToToday')}
          </button>
        </DetailField>

        <DetailField icon={Timer} label={t('flow.taskDetail.cycle')}>
          <FlowSelect
            label={t('flow.taskDetail.cycle')}
            value={task.cycleId ?? ''}
            options={cycleOptions}
            // Empty returns the task to the backlog; a cycle puts it at the end
            // of that cycle.
            onChange={(cycleId) => updateTask(task.id, { cycleId })}
            disabled={!canEdit || cycleOptions.length === 0}
            placeholder={t('flow.taskDetail.noCyclesInProject')}
            muted={!task.cycleId}
          />
        </DetailField>

        {hasQueryFailed(milestonesQuery) ? (
          <div role="alert" className="text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
            <span>{t('flow.loadFailed.description')} </span>
            <button
              type="button"
              onClick={() => void milestonesQuery.refetch()}
              className="flow-focus underline"
              style={{ color: 'var(--flow-text)' }}
            >
              {t('flow.loadFailed.retry')}
            </button>
          </div>
        ) : (
          <DetailField icon={MilestoneIcon} label={t('flow.taskDetail.milestone')}>
            <FlowSelect
              label={t('flow.taskDetail.milestone')}
              value={milestone?.id ?? ''}
              options={
                milestones.length === 0
                  ? []
                  : [
                      { value: '', label: t('flow.taskDetail.noMilestone') },
                      ...milestones.map((m) => ({ value: m.id, label: m.name })),
                    ]
              }
              onChange={(milestoneId) => updateTask(task.id, { milestoneId })}
              disabled={!canEdit || milestones.length === 0}
              placeholder={t('flow.taskDetail.noMilestonesInProject')}
              muted={!milestone}
            />
          </DetailField>
        )}

        {task.projectId && (
          <TaskCustomFields
            taskId={String(task.id)}
            projectId={String(task.projectId)}
            values={task.fieldValues}
            canEdit={canEdit}
            people={projectMembers.map((m) => ({ id: String(m.userId), name: m.name }))}
            Row={DetailField}
          />
        )}

        <DetailField
          icon={Link2}
          guide="flow.task.relations"
          label={t('flow.taskDetail.relations')}
        >
          <RelationsSection
            taskId={String(task.id)}
            identifier={task.identifier ?? String(task.id)}
            canEdit={canEdit}
            onOpenTask={(relatedId) => {
              // In the drawer, following a relation swaps which task the
              // drawer shows. On the standalone page there is no drawer to
              // swap, so it navigates (rtylr#1079).
              if (taskId !== undefined) {
                openTask(relatedId);
                return;
              }
              void navigate({ to: '/flow/task/$id', params: { id: relatedId } });
            }}
          />
        </DetailField>

        <DetailField icon={Tag} label={t('flow.taskDetail.labels')}>
          <div className="flex flex-wrap gap-1">
            {taskLabels.map((l) => (
              <LabelChip
                key={l.id}
                label={{ id: String(l.id), name: l.name, color: l.color }}
                small
                onRemove={canEdit ? () => handleToggleLabel(l.id) : undefined}
              />
            ))}
            {canEdit && (
              <LabelPicker
                selectedIds={taskLabelIds}
                onChange={(ids) =>
                  setTaskLabelsMut.mutate({ task_id: Number(task.id), label_ids: ids.map(Number) })
                }
                trigger={
                  <button
                    type="button"
                    aria-label={t('flow.labels.editTaskLabels')}
                    className="text-flow-meta px-1.5 py-0.5 rounded-sm hover:bg-[var(--flow-hover)]"
                    style={{ color: 'var(--flow-text-dim)' }}
                  >
                    {taskLabels.length === 0
                      ? t('flow.taskDetail.addLabel')
                      : t('flow.taskDetail.addShort')}
                  </button>
                }
              />
            )}
          </div>
        </DetailField>
      </Movable>
      {printing && (
        <TaskPrintView
          identifier={task.identifier ?? task.id}
          projectName={project?.name || task.projectName || ''}
          title={task.title}
          description={displayDescription(task.description)}
          fields={[
            {
              label: t('flow.taskDetail.status'),
              value: (() => {
                const current = projectStatuses.find((s) => s.id === currentStatusId);
                return current
                  ? displayStatusName(current.name, t)
                  : t(STATUS_LABEL_KEYS[task.status]);
              })(),
            },
            {
              label: t('flow.taskDetail.priority'),
              value: t(priorityLabelKey(task.priority)),
            },
            {
              label: t('flow.taskDetail.assignee'),
              value: task.assigneeId ? assignee : t('flow.quickCreate.unassigned'),
            },
            { label: t('flow.taskDetail.reporter'), value: reporterName },
            { label: t('flow.taskDetail.dueDate'), value: task.dueDate },
            {
              label: t('flow.taskDetail.estimate'),
              value:
                estimatedHours == null ? '' : `${estimatedHours} ${t('flow.taskDetail.hours')}`,
            },
            { label: t('flow.taskDetail.labels'), value: taskLabels.map((l) => l.name).join(', ') },
          ]}
          subtasks={taskSubtasks}
          comments={taskComments}
          mentionNames={Object.values(peopleNames)}
          onDone={() => setPrinting(false)}
        />
      )}
      <NewStatusDialog
        open={newStatusOpen}
        onOpenChange={setNewStatusOpen}
        onCreate={createAndApplyStatus}
        pending={createStatus.isPending}
      />
      <ConfirmDialog
        guide="flow.task.delete"
        open={confirmingDelete}
        onOpenChange={setConfirmingDelete}
        title={t('flow.taskMenu.deleteTitle')}
        description={
          <>
            {t('flow.taskMenu.deleteConfirmPrefix')} <strong>{task.title}</strong>
            {t('flow.taskMenu.deleteConfirmSuffix')}
            {taskIsEpic && <> {t('flow.epics.deleteKeepsChildren', { count: epicChildCount })}</>}
          </>
        }
        confirmLabel={t('flowCommon.delete')}
        cancelLabel={t('flowCommon.cancel')}
        pending={deleteTaskMut.isPending}
        onConfirm={() => {
          // Wait for the mutation to actually succeed before toasting and
          // navigating away: on failure the user would otherwise see a success
          // toast, leave the page, and the task would still be alive in cache.
          deleteTaskMut.mutate(task.id, {
            onSuccess: (result) => {
              const detached = Number(result?.detachedChildren ?? 0);
              toast.success(
                detached > 0
                  ? t('flowToasts.task.epicDeleted', { count: detached })
                  : t('flowToasts.task.deleted')
              );
              setConfirmingDelete(false);
              closeTask();
            },
            // useDeleteTask already toasts on error.
          });
        }}
      />
    </div>
  );
};

// ── DetailField ───────────────────────────────────────────────────────────────

const DetailField: React.FC<{
  guide?: GuideTopicId;
  icon: React.ComponentType<{ size?: number }>;
  label: string;
  children: React.ReactNode;
}> = ({ icon: Icon, label, children, guide }) => (
  <div className="flow-task-detail-field mb-5">
    <div className="flex items-center gap-1.5 mb-1.5">
      <Icon size={11} />
      <span
        className="flow-task-detail-label text-flow-meta font-medium"
        style={{ color: 'var(--flow-text-muted)' }}
      >
        {label}
      </span>
      {guide && <GuideMarker topic={guide} className="mx-3.5 my-3.5 shrink-0" />}
    </div>
    <div>{children}</div>
  </div>
);

export default TaskDetail;
