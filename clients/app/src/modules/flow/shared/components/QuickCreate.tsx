import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { GuideMarker, type GuideTopicId } from '@voxire/guide';
import React, { useEffect, useRef, useState } from 'react';
import { useOpenTask } from '../lib/useOpenTask';
import { toast } from 'sonner';
import {
  Calendar,
  User,
  CircleUser,
  FolderInput,
  Flag,
  Gauge,
  Tag,
  CircleDot,
  Milestone as MilestoneIcon,
  Timer,
  Hash,
  SlidersHorizontal,
  Shapes,
  X,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { DatePicker } from '@voxire/ui';
import { readTenantItem, removeTenantItem, writeTenantItem } from '@voxire/api';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '../../../../shared/components/ui/dialog';
import { useDiscardGuard } from '../../../../shared/hooks/useDiscardGuard';
import { useParams, useNavigate, useRouterState } from '@tanstack/react-router';
import { useProjects } from '../../features/projects/useProjects';
import { useProject } from '../../features/projects-v2/useAllProjects';
import { apiProjectToProject } from '../lib/projectMapper';
import { canFlowPermission } from '../lib/roleUtils';
import { useFlowStore, Task } from '../stores/flowStore';
import { useUserStore } from '../stores/userStore';
import { Button } from '../../../../shared/components/ui/button';
import ProjectSelect from './ProjectSelect';
import PriorityIcon from './PriorityIcon';
import { cn, getInitials } from '../lib/utils';
import { getCurrentUserId } from '../lib/currentUser';
import { displayUserName } from '../lib/userDisplay';
import EffortPicker from './EffortPicker';
import { useAddAttachment, useCreateTask } from '../../features/tasks/useTasks';
import AttachmentUpload, { attachmentErrorMessage, uploadTaskFile } from './AttachmentUpload';
import { newClientKey } from '../../features/time/useWorkDay';
import { useLabels } from '../../features/tasks/useLabels';
import { LabelChip } from './LabelChip';
import LabelPicker from './LabelPicker';
import { useProjectStatuses } from '../../features/projects/useStatuses';
import { useMilestones } from '../../features/milestones/useMilestones';
import { useTaskTemplates } from '../../features/tasks/useTaskTemplates';
import { templateFor } from '../lib/taskTemplates';
import { TASK_TYPES } from '../lib/taskHierarchy';
import type { TaskType } from '../stores/flowStore';
import { useCycles } from '../../features/cycles/useCycles';
import {
  useIsDeveloperProject,
  useProjectPointsScale,
} from '../../features/projects-v2/useDeveloperMode';
import { formatPoints, pointsOptions } from '../lib/storyPoints';
import {
  defaultStatus,
  displayStatusName,
  sortStatuses,
} from '../../features/projects/statusUtils';
import FlowSelect from './FlowSelect';
import CustomFieldInput from './CustomFieldInput';
import { withAlpha } from '../lib/colorUtils';
import { useProjectFields } from '../../features/projects/useFields';
import { useProjectMembers } from '../../features/projects/useProjectMembers';
import type { ApiField, ApiTaskFieldValue, ApiTaskTemplate } from '../services/flowApi';
import { initialFieldValues, missingRequiredFields, toFieldValueInputs } from '../lib/customFields';

const NO_TEMPLATES: ApiTaskTemplate[] = [];
const NO_FIELDS: ApiField[] = [];

function FieldRow({
  guide,
  label,
  icon: Icon,
  children,
}: {
  guide?: GuideTopicId;
  label: string;
  icon?: React.ComponentType<{ size?: number; className?: string; style?: React.CSSProperties }>;
  children: React.ReactNode;
}) {
  return (
    <div
      className="flex items-start gap-3 py-2.5"
      style={{ borderBottom: '1px solid var(--flow-border)' }}
    >
      <div
        className="flex items-center gap-2 w-[100px] shrink-0 pt-0.5"
        style={{ color: 'var(--flow-text-muted)' }}
      >
        {Icon && <Icon size={14} className="shrink-0 opacity-70" />}
        <span className="text-flow-meta font-medium">{label}</span>
      </div>
      <div className="flex-1 min-w-0 text-flow-body">{children}</div>
      {guide && <GuideMarker topic={guide} className="mx-3.5 my-2 self-center shrink-0" />}
    </div>
  );
}

const CREATE_MORE_KEY = 'flow.quickCreate.createMore';

/**
 * "Create more" lasts for the visit, like the task filters, and is kept per
 * business through the tenant storage helpers.
 */
const createMoreStorage = (): { storage: Storage } | undefined =>
  typeof window !== 'undefined' ? { storage: window.sessionStorage } : undefined;

function readCreateMore(): boolean {
  try {
    return readTenantItem(CREATE_MORE_KEY, createMoreStorage()) === '1';
  } catch {
    return false;
  }
}

function writeCreateMore(on: boolean) {
  try {
    if (on) writeTenantItem(CREATE_MORE_KEY, '1', createMoreStorage());
    else removeTenantItem(CREATE_MORE_KEY, createMoreStorage());
  } catch {
    // Storage can be unavailable (private mode); the toggle still works for this dialog.
  }
}

export const QuickCreate: React.FC = () => {
  const { t, i18n } = useTranslation();
  const openTask = useOpenTask();
  const navigate = useNavigate();
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const quickCreateOpen = useFlowStore((state) => state.quickCreateOpen);
  const quickCreateColumnId = useFlowStore((state) => state.quickCreateColumnId);
  const quickCreateCycleId = useFlowStore((state) => state.quickCreateCycleId);
  const setQuickCreateOpen = useFlowStore((state) => state.setQuickCreateOpen);
  const user = useUserStore((s) => s.user);
  const { projectId: currentProjectId } = useParams({ strict: false });
  const { data: currentProject } = useProject(quickCreateOpen ? currentProjectId : undefined);
  const currentProjectRecycled = Boolean(currentProject?.archivedAt);
  const canCreate = canFlowPermission('flow:tasks:create', user?.effectiveAccess);
  const { data: availableProjects } = useProjects({
    enabled: quickCreateOpen && canFlowPermission('flow:projects:view', user?.effectiveAccess),
  });
  useEffect(() => {
    if (availableProjects)
      useFlowStore.getState().setProjects(availableProjects.map(apiProjectToProject));
  }, [availableProjects]);
  const createTaskMutation = useCreateTask();
  const addAttachment = useAddAttachment();
  const canAttach = canCreate && canFlowPermission('flow:tasks:edit', user?.effectiveAccess);
  const [files, setFiles] = useState<File[]>([]);
  const { data: labels = [] } = useLabels();

  const [title, setTitle] = useState('');
  const [description, setDescription] = useState('');
  const [taskType, setTaskType] = useState<TaskType>('task');
  // True while the description is a template the user has not edited, so a
  // type or project change may swap it for another template.
  const [templated, setTemplated] = useState(false);
  const [projectId, setProjectId] = useState<string>('');
  const [priority, setPriority] = useState<Task['priority']>('medium');
  const [dueDate, setDueDate] = useState('');
  const [assignToMe, setAssignToMe] = useState(true);
  const [effortMinutes, setEffortMinutes] = useState<number | undefined>(30);
  const [labelIds, setLabelIds] = useState<string[]>([]);
  const [statusId, setStatusId] = useState('');
  const [milestoneId, setMilestoneId] = useState('');
  const { data: projectMilestones = [] } = useMilestones(quickCreateOpen ? projectId : '');
  const { data: templates = NO_TEMPLATES } = useTaskTemplates(
    quickCreateOpen && projectId ? projectId : undefined
  );
  const [cycleId, setCycleId] = useState('');
  const { data: projectCycles = [] } = useCycles(quickCreateOpen ? projectId : undefined);
  const openCycles = projectCycles.filter((c) => c.status !== 'completed');
  const [storyPoints, setStoryPoints] = useState('');
  const isDeveloperProject = useIsDeveloperProject(
    quickCreateOpen && projectId ? projectId : undefined
  );
  const pointsScale = useProjectPointsScale(quickCreateOpen && projectId ? projectId : undefined);
  const { data: rawStatuses } = useProjectStatuses(quickCreateOpen ? projectId : '');
  const statuses = rawStatuses ? sortStatuses(rawStatuses) : [];
  // A stable empty list: a fresh `[]` each render would re-run the reset below forever.
  const projectFields = useProjectFields(quickCreateOpen ? projectId : '').data ?? NO_FIELDS;
  const { data: projectMembers = [] } = useProjectMembers(
    quickCreateOpen && projectFields.some((f) => f.type === 'person') ? projectId : undefined
  );
  const [fieldValues, setFieldValues] = useState<Record<string, ApiTaskFieldValue>>({});
  // A text field hands over its value when it loses the focus, so typing in it
  // is noted here as well.
  const fieldTypedRef = useRef(false);
  const [missingFields, setMissingFields] = useState<string[]>([]);

  const [createMore, setCreateMore] = useState(readCreateMore);
  // Set synchronously, so a second click or Ctrl+Enter that lands before the
  // next render cannot send the task again.
  const sendingRef = useRef(false);
  const [sending, setSending] = useState(false);
  // One key per task: kept after a failure, so a retry of a create that did
  // reach the server returns that task, and replaced after a success.
  const clientKeyRef = useRef<string | null>(null);
  const titleRef = useRef<HTMLTextAreaElement>(null);
  const returnFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    setFiles([]);
    if (quickCreateOpen) {
      setTitle('');
      setDescription('');
      setTaskType('task');
      setTemplated(false);
      setProjectId(currentProjectId ?? '');
      setPriority('medium');
      setDueDate('');
      setAssignToMe(true);
      setEffortMinutes(30);
      setLabelIds([]);
      setMilestoneId('');
      // Opened from a Backlog section: preselect that cycle.
      setCycleId(quickCreateCycleId ?? '');
      setStoryPoints('');
      clientKeyRef.current = null;
    }
  }, [quickCreateOpen, currentProjectId, quickCreateCycleId]);

  // A project in the recycle bin takes no tasks. This can be known only after
  // the dialog opened, so it changes the project alone and keeps what was typed.
  useEffect(() => {
    if (!quickCreateOpen || !currentProjectRecycled) return;
    setProjectId((id) => (id === currentProjectId ? '' : id));
  }, [quickCreateOpen, currentProjectId, currentProjectRecycled]);

  // Picking a type fills the description from the project's template (or the
  // built-in bug one) unless the user has already written something.
  useEffect(() => {
    if (!quickCreateOpen) return;
    if (description.trim() !== '' && !templated) return;
    const next = templateFor(taskType, templates, t);
    setDescription(next);
    setTemplated(next !== '');
    // Only a type or template change should refill; typing must not.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [taskType, templates, quickCreateOpen]);

  // Custom fields belong to the project, so a new project starts from its
  // own defaults rather than carrying values the next one cannot hold.
  useEffect(() => {
    if (!quickCreateOpen) return;
    setFieldValues(initialFieldValues(projectFields));
    fieldTypedRef.current = false;
    setMissingFields([]);
  }, [quickCreateOpen, projectFields]);

  // The status follows the project: a board column's own status when the
  // dialog was opened from that column, otherwise the project's default.
  useEffect(() => {
    if (!quickCreateOpen || !rawStatuses) return;
    setStatusId((current) => {
      if (rawStatuses.some((s) => s.id === current)) return current;
      const fromColumn =
        projectId === currentProjectId && quickCreateColumnId
          ? rawStatuses.find((s) => s.id === quickCreateColumnId)
          : undefined;
      return (fromColumn ?? defaultStatus(rawStatuses))?.id ?? '';
    });
  }, [quickCreateOpen, rawStatuses, projectId, currentProjectId, quickCreateColumnId]);

  const submit = async () => {
    if (!title.trim()) {
      toast.error(t('flowToasts.task.titleRequired'));
      return;
    }
    if (!canCreate || sendingRef.current) return;
    const missing = missingRequiredFields(projectFields, fieldValues);
    if (missing.length > 0) {
      const names = missing.map((f) => f.name).join(', ');
      setMissingFields(missing.map((f) => f.id));
      toast.error(t('flow.fields.requiredMissing', { names }));
      return;
    }

    const uid = getCurrentUserId();
    sendingRef.current = true;
    setSending(true);
    clientKeyRef.current ??= newClientKey();

    try {
      const res = await createTaskMutation.mutateAsync({
        title: title.trim(),
        projectId: projectId || undefined,
        // A task's column is its status, so section_id carries the pick.
        sectionId: statuses.some((s) => s.id === statusId) ? statusId : undefined,
        priority,
        description: description.trim() || undefined,
        dueDate: dueDate || undefined,
        assigneeId: assignToMe ? (uid ?? undefined) : undefined,
        effortMinutes,
        labels: labelIds.length > 0 ? labelIds : undefined,
        milestoneId: projectMilestones.some((m) => m.id === milestoneId) ? milestoneId : undefined,
        fieldValues: toFieldValueInputs(projectFields, fieldValues),
        taskType: taskType === 'task' ? undefined : taskType,
        cycleId: openCycles.some((c) => c.id === cycleId) ? cycleId : undefined,
        storyPoints: isDeveloperProject && storyPoints ? Number(storyPoints) : undefined,
        clientKey: clientKeyRef.current,
      });
      clientKeyRef.current = null;
      const task = res.task;
      const taskId = String(task.id);
      toast.success(t('flowToasts.task.createdWithId', { id: task.identifier ?? taskId }), {
        description: task.title,
      });
      // The task is already saved. An attachment failure must not resubmit it.
      let failed = false;
      if (canAttach) {
        for (const file of files) {
          try {
            const uploaded = await uploadTaskFile(file);
            await addAttachment.mutateAsync({ taskId, ...uploaded });
          } catch (error) {
            failed = true;
            toast.error(`${file.name}: ${attachmentErrorMessage(error, t)}`);
          }
        }
      }
      setFiles([]);
      if (createMore && !failed) {
        // Keep project, status, type and the other picks; start the next title fresh.
        setTitle('');
        if (!templated) setDescription('');
        // Back to each field's default, as a freshly opened form starts.
        setFieldValues(initialFieldValues(projectFields));
        fieldTypedRef.current = false;
        setMissingFields([]);
        setStoryPoints('');
        // After React re-renders the cleared form, so focus lands on the empty title.
        window.setTimeout(() => titleRef.current?.focus(), 0);
        return;
      }
      setQuickCreateOpen(false);
      if (canFlowPermission('flow:tasks:view', user?.effectiveAccess)) {
        if (pathname.startsWith('/flow/')) openTask(taskId);
        else void navigate({ to: '/flow/my-issues', search: { openTask: taskId } });
      }
    } catch {
      // error toast handled by mutation onError
    } finally {
      sendingRef.current = false;
      setSending(false);
    }
  };

  const initialFields = JSON.stringify(initialFieldValues(projectFields));
  // Picks that "Create more" carries over to the next task do not count.
  const { requestClose, discardPrompt } = useDiscardGuard({
    hasInput: () =>
      files.length > 0 ||
      title.trim() !== '' ||
      (description.trim() !== '' && !templated) ||
      fieldTypedRef.current ||
      JSON.stringify(fieldValues) !== initialFields,
    onDiscard: () => setQuickCreateOpen(false),
    fallbackFocusRef: titleRef,
  });

  const priorities: Task['priority'][] = ['urgent', 'high', 'medium', 'low', 'no_priority'];
  const assigneeName = displayUserName(user);

  return (
    <Dialog open={quickCreateOpen} onOpenChange={sending ? undefined : requestClose}>
      <DialogContent
        className="portal-flow-dialog flex flex-col sm:max-w-lg"
        dir={i18n.dir()}
        closeLabel={t('flowCommon.close')}
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          returnFocusRef.current =
            document.activeElement instanceof HTMLElement &&
            document.activeElement !== document.body
              ? document.activeElement
              : null;
          titleRef.current?.focus();
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          const target = returnFocusRef.current?.isConnected
            ? returnFocusRef.current
            : document.querySelector<HTMLButtonElement>('[data-portal-command-trigger]');
          target?.focus();
        }}
      >
        <DialogHeader className="shrink-0">
          <GuideBeside guide="flow.new-task" className="min-h-11 gap-4 pe-3.5">
            <DialogTitle>{t('flow.quickCreate.title')}</DialogTitle>
          </GuideBeside>
          <DialogDescription>{t('flow.quickCreate.subtitle')}</DialogDescription>
        </DialogHeader>

        {/* Body */}
        <div className="min-h-0 flex-1 overflow-y-auto px-6 pb-6" inert={sending}>
          <textarea
            ref={titleRef}
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
                e.preventDefault();
                submit();
              }
            }}
            aria-label={t('flow.quickCreate.titlePlaceholder')}
            placeholder={t('flow.quickCreate.titlePlaceholder')}
            rows={2}
            className="flow-task-name"
          />

          <div className="mt-1">
            <FieldRow label={t('flowCommon.assignee')} icon={User}>
              <div className="flex items-center gap-2 flex-wrap">
                <button
                  type="button"
                  onClick={() => setAssignToMe(true)}
                  className={cn(
                    'inline-flex items-center gap-2 rounded-md px-2.5 py-1.5 text-flow-meta font-medium transition-colors',
                    assignToMe ? '' : 'hover:bg-[var(--flow-hover)]'
                  )}
                  style={{
                    background: assignToMe ? 'var(--flow-hover)' : 'transparent',
                    color: 'var(--flow-text)',
                    border: assignToMe
                      ? `1px solid ${withAlpha('var(--accent)', 27)}`
                      : '1px solid transparent',
                  }}
                >
                  <span
                    className="h-6 w-6 rounded-full flex items-center justify-center text-flow-meta font-bold"
                    style={{
                      background: 'var(--accent-muted)',
                      color: 'var(--accent-on-muted)',
                    }}
                  >
                    {getInitials(assigneeName)}
                  </span>
                  {assigneeName}
                </button>
                <button
                  type="button"
                  onClick={() => setAssignToMe(false)}
                  className={cn(
                    'inline-flex items-center gap-1.5 rounded-md px-2.5 py-1.5 text-flow-meta transition-colors',
                    !assignToMe ? '' : 'hover:bg-[var(--flow-hover)]'
                  )}
                  style={{
                    background: !assignToMe ? 'var(--flow-hover)' : 'transparent',
                    color: 'var(--flow-text-muted)',
                    border: !assignToMe ? '1px solid var(--flow-border)' : '1px solid transparent',
                  }}
                >
                  <CircleUser size={14} />
                  {t('flow.quickCreate.unassigned')}
                </button>
              </div>
            </FieldRow>

            <FieldRow guide="flow.new-task.effort" label={t('flow.taskDetail.effort')} icon={Gauge}>
              <EffortPicker value={effortMinutes} onChange={setEffortMinutes} />
            </FieldRow>

            <FieldRow label={t('flowCommon.dueDate')} icon={Calendar}>
              <DatePicker
                value={dueDate}
                onChange={setDueDate}
                locale={i18n.language}
                aria-label={t('flowCommon.dueDate')}
                wrapperClassName="max-w-[200px]"
                className="h-9 min-h-0 py-1.5 text-flow-body"
                labels={{
                  placeholder: t('flowCommon.dueDate'),
                  previousMonth: t('flowCommon.datePicker.previousMonth'),
                  nextMonth: t('flowCommon.datePicker.nextMonth'),
                }}
              />
            </FieldRow>

            <FieldRow guide="flow.new-task.template" label={t('flow.taskType.label')} icon={Shapes}>
              <div className="max-w-[240px]">
                <FlowSelect
                  label={t('flow.taskType.label')}
                  value={taskType}
                  options={TASK_TYPES.map((type) => ({
                    value: type,
                    label: t(`flow.taskType.${type}`),
                  }))}
                  onChange={(value) => setTaskType(value as TaskType)}
                />
              </div>
            </FieldRow>

            <FieldRow
              guide="flow.new-task.project"
              label={t('flow.time.project')}
              icon={FolderInput}
            >
              <div className="-ml-1">
                <ProjectSelect
                  value={projectId}
                  onChange={(next) => {
                    setProjectId(next);
                    // Milestones and cycles belong to one project.
                    setMilestoneId('');
                    setCycleId('');
                    setStoryPoints('');
                  }}
                  allowPersonal
                />
              </div>
            </FieldRow>

            {statuses.length > 0 && (
              <FieldRow label={t('flow.taskDetail.status')} icon={CircleDot}>
                <div className="max-w-[240px]">
                  <FlowSelect
                    label={t('flow.taskDetail.status')}
                    value={statusId}
                    options={statuses.map((s) => ({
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
                    onChange={setStatusId}
                  />
                </div>
              </FieldRow>
            )}

            {projectMilestones.length > 0 && (
              <FieldRow label={t('flow.taskDetail.milestone')} icon={MilestoneIcon}>
                <div className="max-w-[240px]">
                  <FlowSelect
                    label={t('flow.taskDetail.milestone')}
                    value={milestoneId}
                    options={[
                      { value: '', label: t('flow.taskDetail.noMilestone') },
                      ...projectMilestones.map((m) => ({ value: m.id, label: m.name })),
                    ]}
                    onChange={setMilestoneId}
                    muted={!milestoneId}
                  />
                </div>
              </FieldRow>
            )}

            {isDeveloperProject && (
              <FieldRow label={t('flow.taskDetail.points')} icon={Hash}>
                <div className="max-w-[240px]">
                  <FlowSelect
                    label={t('flow.taskDetail.points')}
                    value={storyPoints}
                    options={[
                      { value: '', label: t('flow.taskDetail.noPoints') },
                      ...pointsOptions(pointsScale).map((p) => ({
                        value: String(p),
                        label: formatPoints(p, pointsScale),
                      })),
                    ]}
                    onChange={setStoryPoints}
                    muted={!storyPoints}
                  />
                </div>
              </FieldRow>
            )}

            {openCycles.length > 0 && (
              <FieldRow guide="flow.new-task.cycle" label={t('flow.taskDetail.cycle')} icon={Timer}>
                <div className="max-w-[240px]">
                  <FlowSelect
                    label={t('flow.taskDetail.cycle')}
                    value={cycleId}
                    options={[
                      { value: '', label: t('flow.taskDetail.noCycle') },
                      ...openCycles.map((c) => ({ value: c.id, label: c.name })),
                    ]}
                    onChange={setCycleId}
                    muted={!cycleId}
                  />
                </div>
              </FieldRow>
            )}

            {projectFields.map((field) => {
              const missing = missingFields.includes(field.id);
              return (
                <FieldRow
                  key={field.id}
                  label={field.required ? `${field.name} *` : field.name}
                  icon={SlidersHorizontal}
                >
                  <div
                    className="max-w-[240px]"
                    data-quick-create-field={field.id}
                    onInput={() => {
                      fieldTypedRef.current = true;
                    }}
                  >
                    <CustomFieldInput
                      field={field}
                      value={fieldValues[field.id]}
                      people={projectMembers.map((m) => ({ id: String(m.userId), name: m.name }))}
                      onChange={(next) => {
                        setFieldValues((current) => ({ ...current, [field.id]: next }));
                        setMissingFields((current) => current.filter((id) => id !== field.id));
                      }}
                    />
                    {missing && (
                      <p
                        role="alert"
                        className="mt-1 text-flow-meta"
                        style={{ color: 'var(--flow-danger-fg)' }}
                      >
                        {t('flow.fields.required')}
                      </p>
                    )}
                  </div>
                </FieldRow>
              );
            })}

            <FieldRow label={t('flowCommon.priority')} icon={Flag}>
              <div className="flex items-center gap-1 flex-wrap">
                {priorities.map((p) => (
                  <button
                    key={p}
                    type="button"
                    onClick={() => setPriority(p)}
                    className="min-h-8 px-2 rounded-md flex items-center justify-center transition-colors"
                    style={{
                      background: priority === p ? 'var(--flow-hover)' : 'transparent',
                      border:
                        priority === p ? '1px solid var(--flow-border)' : '1px solid transparent',
                    }}
                    aria-pressed={priority === p}
                  >
                    <PriorityIcon priority={p} showLabel />
                  </button>
                ))}
              </div>
            </FieldRow>

            <FieldRow label={t('flowCommon.settings.labels')} icon={Tag}>
              <div className="flex flex-wrap items-center gap-1">
                {labels
                  .filter((l) => labelIds.includes(String(l.id)))
                  .map((l) => (
                    <LabelChip
                      key={l.id}
                      label={{ id: String(l.id), name: l.name, color: l.color }}
                      small
                      onRemove={() => setLabelIds((ids) => ids.filter((id) => id !== String(l.id)))}
                    />
                  ))}
                <LabelPicker
                  selectedIds={labelIds}
                  onChange={setLabelIds}
                  trigger={
                    <button
                      type="button"
                      aria-label={t('flow.labels.editTaskLabels')}
                      className="flow-focus rounded-sm px-1.5 py-0.5 text-flow-meta hover:bg-[var(--flow-hover)]"
                      style={{ color: 'var(--flow-text-dim)' }}
                    >
                      {labelIds.length === 0
                        ? t('flow.taskDetail.addLabel')
                        : t('flow.taskDetail.addShort')}
                    </button>
                  }
                />
              </div>
            </FieldRow>
          </div>

          <div className="mt-4">
            <p
              className="text-flow-meta font-semibold uppercase tracking-wide mb-2"
              style={{ color: 'var(--flow-text-muted)' }}
            >
              {t('flowCommon.description')}
            </p>
            <textarea
              value={description}
              onChange={(e) => {
                setDescription(e.target.value);
                setTemplated(false);
              }}
              placeholder={t('flow.quickCreate.descriptionPlaceholder')}
              rows={6}
              className="w-full rounded-lg px-3 py-2.5 text-flow-body leading-relaxed resize-y min-h-[120px] placeholder:opacity-45"
              style={{
                background: 'var(--flow-input-bg)',
                border: '1px solid var(--flow-border-control)',
                color: 'var(--flow-text)',
              }}
            />
          </div>
          {canAttach && (
            <div className="mt-4">
              {files.map((file, index) => (
                <div key={index} className="flex items-center gap-2 text-flow-meta">
                  <span className="min-w-0 flex-1 truncate">{file.name}</span>
                  <button
                    type="button"
                    className="p-2"
                    aria-label={`${t('flow.taskDetail.removeAttachmentLabel')}: ${file.name}`}
                    onClick={() => setFiles((prev) => prev.filter((_, i) => i !== index))}
                  >
                    <X size={16} />
                  </button>
                </div>
              ))}
              <GuideBeside guide="flow.new-task.attachments" className="min-h-11 gap-4 pe-3.5">
                <AttachmentUpload
                  attachments={[]}
                  disabled={sending}
                  onQueue={(file) => setFiles((prev) => [...prev, file])}
                />
              </GuideBeside>
            </div>
          )}
        </div>

        <DialogFooter className="shrink-0 sm:items-center">
          <GuideBeside guide="flow.new-task.more" className="gap-4 pe-3.5 sm:me-auto">
            <label className="flex min-h-11 cursor-pointer items-center gap-2 text-flow-meta sm:me-auto">
              <input
                type="checkbox"
                checked={createMore}
                disabled={sending}
                onChange={(e) => {
                  setCreateMore(e.target.checked);
                  writeCreateMore(e.target.checked);
                }}
                className="size-4 accent-[var(--accent)]"
              />
              <span style={{ color: 'var(--flow-text-muted)' }}>
                {t('flow.quickCreate.createMore')}
              </span>
            </label>
          </GuideBeside>
          <Button variant="outline" disabled={sending} onClick={requestClose}>
            {t('flowCommon.cancel')}
          </Button>
          <Button
            onClick={submit}
            disabled={!title.trim() || !canCreate || sending || createTaskMutation.isPending}
          >
            {sending || createTaskMutation.isPending
              ? t('flow.quickCreate.creating')
              : t('flow.quickCreate.createTask')}
          </Button>
        </DialogFooter>
        {discardPrompt}
      </DialogContent>
    </Dialog>
  );
};

export default QuickCreate;
