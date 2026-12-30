import { GuideBeside } from '../../../../../shared/components/GuideBeside';
import React, { useEffect, useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from '@tanstack/react-router';
import {
  ArrowRightLeft,
  CalendarClock,
  Check,
  Mail,
  MessageSquare,
  Pencil,
  Phone,
  StickyNote,
  Trash2,
  Trophy,
  Users,
  XCircle,
} from 'lucide-react';
import { Field, FieldGrid, TextInput } from './fields';
import { Button, Modal } from '../../../shared/components/ui';
import {
  ACTIVITY_TYPES,
  type ActivityType,
  addDaysISO,
  CALL_OUTCOMES,
  type CallOutcome,
  dateOf,
  formatDay,
  formatRelative,
  type SalesTask,
  TASK_TYPES,
  type TaskType,
  telHref,
  todayISO,
} from '../data/model';
import {
  useActivities,
  useCompleteTask,
  useCreateTask,
  useDeleteActivity,
  useDeleteTask,
  useLogActivity,
  useTaskList,
  useUpdateTask,
  salesErrorMessage,
} from '../data/queries';
import { askCallOutcome } from '../data/finishedCalls';
import { canCrmPermission } from '../../../shared/lib/crmPermissions';
import { DueDate, useNextPageOnScroll, useRepNames } from './common';

export const ACTIVITY_ICONS: Record<string, React.ComponentType<{ size?: number }>> = {
  call: Phone,
  email: Mail,
  meeting: Users,
  sms: MessageSquare,
  note: StickyNote,
  stage_change: ArrowRightLeft,
};

const FOLLOW_UPS = [
  { key: 'none', days: null },
  { key: 'tomorrow', days: 1 },
  { key: 'inThreeDays', days: 3 },
  { key: 'nextWeek', days: 7 },
  { key: 'pick', days: null },
] as const;

type Subject = { leadId?: string; dealId?: string };

/**
 * Logs a touch on a lead or deal. A call needs its outcome; any touch can
 * schedule the next one as a task. With `taskId` it logs the call of that
 * task and nothing else.
 */
export const LogActivityPanel: React.FC<{
  subject: Subject;
  taskId?: string;
  phone?: string;
  /** Called after a touch is saved, with the call outcome when it was a call. */
  onLogged?: (outcome?: CallOutcome) => void;
  compact?: boolean;
}> = ({ subject, taskId, phone, onLogged, compact }) => {
  const { t, i18n } = useTranslation();
  const [type, setType] = useState<ActivityType>('call');
  const [outcome, setOutcome] = useState<CallOutcome | undefined>();
  const [notes, setNotes] = useState('');
  const [minutes, setMinutes] = useState('');
  const [followUp, setFollowUp] = useState<(typeof FOLLOW_UPS)[number]['key']>('none');
  const [followUpDate, setFollowUpDate] = useState(addDaysISO(1));
  const [finishes, setFinishes] = useState('');
  const log = useLogActivity();
  const hintId = useId();
  // The call of a task belongs to finishing it. The next follow-up is a new task.
  const canFinish = canCrmPermission('crm:customers:edit');
  const canFollowUp = !taskId || canCrmPermission('crm:customers:create');
  const openTasks = useSubjectTasks(subject, canFinish && !taskId);
  const openCalls = openTasks.tasks.isPlaceholderData
    ? []
    : openTasks.items.filter((task) => task.id && task.type === 'call');
  const finished = taskId ?? openCalls.find((task) => task.id === finishes)?.id;

  const dueDate =
    followUp === 'none'
      ? undefined
      : followUp === 'pick'
        ? followUpDate
        : addDaysISO(FOLLOW_UPS.find((item) => item.key === followUp)?.days ?? 1);
  const ready = type === 'call' ? Boolean(outcome) : type !== 'note' || notes.trim() !== '';
  const blockedHint = ready
    ? undefined
    : type === 'call'
      ? t('crmSales.activity.pickOutcome')
      : t('crmSales.activity.notesRequired');

  const submit = (): void => {
    if (!ready) return;
    const duration = Number(minutes);
    log.mutate(
      {
        ...subject,
        type,
        outcome: type === 'call' ? outcome : undefined,
        notes: notes.trim() || undefined,
        durationSeconds:
          type === 'call' && Number.isFinite(duration) && duration > 0
            ? Math.round(duration * 60)
            : undefined,
        taskId: type === 'call' ? finished : undefined,
        followUp: dueDate
          ? {
              ...subject,
              type: type === 'note' ? 'todo' : type === 'sms' ? 'call' : type,
              title: t('crmSales.activity.followUpTitle'),
              dueDate,
            }
          : undefined,
      },
      {
        onSuccess: () => {
          const logged = type === 'call' ? outcome : undefined;
          setOutcome(undefined);
          setNotes('');
          setMinutes('');
          setFollowUp('none');
          setFinishes('');
          onLogged?.(logged);
        },
      }
    );
  };

  const href = telHref(phone);
  return (
    <section className="sales-panel" aria-label={t('crmSales.activity.logTitle')}>
      {!taskId && (
        <div className="sales-panel-head">
          <GuideBeside
            guide="crm.tasks.log"
            enabled={canCrmPermission('crm:customers:create')}
            className="gap-4 pe-5 min-h-11"
          >
            <h2>{t('crmSales.activity.logTitle')}</h2>
          </GuideBeside>
          {href && !compact && (
            <a className="sales-contact-line" href={href}>
              <Phone size={14} aria-hidden="true" />
              <bdi dir="ltr">{phone}</bdi>
            </a>
          )}
        </div>
      )}
      {!taskId && (
        <div className="sales-chip-row" role="group" aria-label={t('crmSales.activity.type')}>
          {ACTIVITY_TYPES.map((item) => {
            const Icon = ACTIVITY_ICONS[item];
            return (
              <button
                key={item}
                type="button"
                className="sales-chip"
                aria-pressed={type === item}
                onClick={() => setType(item)}
              >
                <Icon size={13} />
                {t(`crmSales.activityType.${item}`)}
              </button>
            );
          })}
        </div>
      )}
      {type === 'call' && (
        <div className="sales-outcomes" role="group" aria-label={t('crmSales.activity.outcome')}>
          {CALL_OUTCOMES.map((item) => (
            <button
              key={item}
              type="button"
              className="sales-chip"
              aria-pressed={outcome === item}
              onClick={() => setOutcome(item)}
            >
              {t(`crmSales.outcome.${item}`)}
            </button>
          ))}
        </div>
      )}
      <textarea
        className="sales-textarea"
        aria-label={t('crmSales.activity.notes')}
        placeholder={t('crmSales.activity.notesPlaceholder')}
        value={notes}
        onChange={(event) => setNotes(event.target.value)}
      />
      <div className="sales-filters">
        {type === 'call' && (
          <label
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 6,
              fontSize: 12,
              color: 'var(--hub-text-muted)',
            }}
          >
            {t('crmSales.activity.minutes')}
            <input
              className="sales-input"
              style={{ width: 70 }}
              inputMode="decimal"
              value={minutes}
              onChange={(event) => setMinutes(event.target.value)}
            />
          </label>
        )}
        {type === 'call' && !taskId && openCalls.length > 0 && (
          <GuideBeside
            guide="crm.tasks.finish"
            enabled={canFinish && canCrmPermission('crm:customers:create')}
            className="min-w-0 min-h-11 gap-4 pe-4"
          >
            <label
              style={{
                display: 'inline-flex',
                minWidth: 0,
                flexWrap: 'wrap',
                alignItems: 'center',
                gap: 6,
                fontSize: 12,
                color: 'var(--hub-text-muted)',
                maxWidth: '100%',
              }}
            >
              <Check size={14} aria-hidden="true" />
              <span style={{ flexShrink: 0 }}>{t('crmSales.activity.finishes')}</span>
              <select
                className="sales-select"
                style={{ minWidth: 0, width: '100%', height: 44, fontSize: 16 }}
                value={finished ?? ''}
                onChange={(event) => setFinishes(event.target.value)}
              >
                <option value="">{t('crmSales.activity.finishesNone')}</option>
                {openCalls.map((task) => (
                  <option key={task.id} value={task.id}>
                    {`${task.title} · ${formatDay(task.dueDate, i18n.language)}`}
                  </option>
                ))}
              </select>
            </label>
          </GuideBeside>
        )}
        {canFollowUp && (
          <GuideBeside
            guide="crm.tasks.follow-up"
            enabled={canCrmPermission('crm:customers:create')}
            className="min-w-0 min-h-11 gap-4 pe-4"
          >
            <label
              className="flex-wrap sm:flex-nowrap"
              style={{
                display: 'inline-flex',
                minWidth: 0,
                alignItems: 'center',
                gap: 6,
                fontSize: 12,
                color: 'var(--hub-text-muted)',
              }}
            >
              <CalendarClock size={14} aria-hidden="true" />
              {t('crmSales.activity.followUp')}
              <select
                className="sales-select w-full sm:w-auto"
                style={{ minWidth: 0, height: 44, fontSize: 16 }}
                value={followUp}
                onChange={(event) => setFollowUp(event.target.value as typeof followUp)}
              >
                {FOLLOW_UPS.map((item) => (
                  <option key={item.key} value={item.key}>
                    {t(`crmSales.activity.followUpOptions.${item.key}`)}
                  </option>
                ))}
              </select>
            </label>
          </GuideBeside>
        )}
        {followUp === 'pick' && (
          <input
            type="date"
            className="sales-input"
            aria-label={t('crmSales.activity.followUpDate')}
            min={todayISO()}
            value={followUpDate}
            onChange={(event) => setFollowUpDate(event.target.value)}
          />
        )}
        <span className="sales-spacer" />
        {blockedHint && (
          <span id={hintId} className="sales-hint">
            {blockedHint}
          </span>
        )}
        <Button
          onClick={submit}
          disabled={!ready || log.isPending}
          aria-describedby={blockedHint ? hintId : undefined}
        >
          {log.isPending ? t('crmSales.common.saving') : t(`crmSales.activity.logAction.${type}`)}
        </Button>
      </div>
    </section>
  );
};

/** A lead's or deal's history, newest first. */
export const Timeline: React.FC<{ subject: Subject }> = ({ subject }) => {
  const { t, i18n } = useTranslation();
  const names = useRepNames();
  const activities = useActivities(subject);
  const sentinel = useNextPageOnScroll(activities);
  const remove = useDeleteActivity();
  const items = activities.data?.pages.flatMap((page) => page.activities ?? []) ?? [];

  return (
    <section className="sales-panel" aria-label={t('crmSales.activity.timeline')}>
      <GuideBeside
        guide="crm.tasks.activity-delete"
        enabled={
          !activities.isError &&
          canCrmPermission('crm:customers:delete') &&
          items.some((item) => item.id && item.type !== 'stage_change')
        }
        className="gap-4 pe-5 min-h-11"
      >
        <h2>{t('crmSales.activity.timeline')}</h2>
      </GuideBeside>
      {activities.isError ? (
        <p role="alert" className="sales-muted">
          {t('crmSales.activity.loadFailed')}
        </p>
      ) : items.length === 0 ? (
        <p className="sales-muted" style={{ margin: 0, fontSize: 13 }}>
          {activities.isPending ? t('crmSales.common.loading') : t('crmSales.activity.empty')}
        </p>
      ) : (
        <ul className="sales-timeline">
          {items.map((item) => {
            const isStageChange = item.type === 'stage_change';
            const Icon = isStageChange
              ? item.outcome === 'won'
                ? Trophy
                : item.outcome === 'lost'
                  ? XCircle
                  : ArrowRightLeft
              : (ACTIVITY_ICONS[item.type ?? 'note'] ?? StickyNote);
            let title: string;
            if (isStageChange) {
              const from = item.fromStage?.trim() ?? '';
              const to = item.toStage?.trim() ?? '';
              if (item.outcome === 'won') {
                title = from
                  ? t('crmSales.activity.stageWon', { from, to })
                  : t('crmSales.activity.stageWonTo', { to });
              } else if (item.outcome === 'lost') {
                title = from
                  ? t('crmSales.activity.stageLost', { from, to })
                  : t('crmSales.activity.stageLostTo', { to });
              } else {
                title = from
                  ? t('crmSales.activity.stageMoved', { from, to })
                  : t('crmSales.activity.stageMovedTo', { to });
              }
            } else if (item.type === 'call' && item.outcome) {
              title = t('crmSales.activity.callWith', {
                outcome: t(`crmSales.outcome.${item.outcome}`),
              });
            } else {
              title = t(`crmSales.activityType.${item.type ?? 'note'}`);
            }
            const lostReason = isStageChange ? (item.lostReason ?? '').trim() : '';
            const minutes = item.durationSeconds ? Math.round(item.durationSeconds / 60) : 0;
            return (
              <li key={item.id}>
                <span className="sales-timeline-icon" aria-hidden="true">
                  <Icon size={14} />
                </span>
                <div style={{ minWidth: 0 }}>
                  <div className="sales-timeline-title">
                    {title}
                    {minutes > 0 && (
                      <span className="sales-muted" style={{ fontWeight: 400 }}>
                        {' · '}
                        {t('crmSales.activity.minutesShort', { count: minutes })}
                      </span>
                    )}
                  </div>
                  {isStageChange
                    ? lostReason && (
                        <p className="sales-timeline-notes">
                          {t('crmSales.activity.lostReason', { reason: lostReason })}
                        </p>
                      )
                    : item.notes && <p className="sales-timeline-notes">{item.notes}</p>}
                  <div className="sales-cell-sub">{names.get(item.createdBy ?? '') ?? ''}</div>
                </div>
                <div style={{ display: 'flex', alignItems: 'flex-start', gap: 4 }}>
                  <time
                    className="sales-timeline-time"
                    dateTime={dateOf(item.occurredAt)?.toISOString()}
                  >
                    {formatRelative(dateOf(item.occurredAt), i18n.language)}
                  </time>
                  {!isStageChange && (
                    <button
                      type="button"
                      className="sales-chip"
                      style={{ minHeight: 24, padding: 4 }}
                      aria-label={t('crmSales.activity.delete')}
                      onClick={() => item.id && remove.mutate(item.id)}
                    >
                      <Trash2 size={12} />
                    </button>
                  )}
                </div>
              </li>
            );
          })}
        </ul>
      )}
      {activities.hasNextPage && (
        <Button
          ref={sentinel}
          variant="outline"
          onClick={() => void activities.fetchNextPage()}
          disabled={activities.isFetchingNextPage}
        >
          {activities.isFetchingNextPage
            ? t('crmSales.common.loading')
            : t('crmSales.common.loadMore')}
        </Button>
      )}
    </section>
  );
};

function EditTaskModal({ task, onClose }: { task: SalesTask; onClose: () => void }) {
  const { t } = useTranslation();
  const formId = useId();
  const update = useUpdateTask();
  const [title, setTitle] = useState(task.title ?? '');
  const [type, setType] = useState(task.type || 'todo');
  const [dueDate, setDueDate] = useState(task.dueDate ?? '');
  const save = (event: React.FormEvent) => {
    event.preventDefault();
    if (!task.id || !title.trim() || !dueDate || update.isPending) return;
    update.mutate(
      { id: task.id, body: { title: title.trim(), type, dueDate, assignedTo: task.assignedTo } },
      { onSuccess: onClose }
    );
  };
  return (
    <Modal
      open
      title={t('crmSales.tasks.edit')}
      onClose={onClose}
      footer={
        <>
          <Button variant="outline" onClick={onClose}>
            {t('crmSales.common.cancel')}
          </Button>
          <Button
            type="submit"
            form={formId}
            disabled={update.isPending || !title.trim() || !dueDate}
          >
            {t('crmSales.common.save')}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={save}>
        <FieldGrid>
          <Field wide label={t('crmSales.tasks.taskTitle')}>
            {(id) => <TextInput id={id} required value={title} onChange={setTitle} />}
          </Field>
          <Field label={t('crmSales.tasks.type')}>
            {(id) => (
              <select
                className="sales-select"
                id={id}
                value={type}
                onChange={(event) => setType(event.target.value)}
              >
                {TASK_TYPES.map((item) => (
                  <option key={item} value={item}>
                    {t(`crmSales.taskType.${item}`)}
                  </option>
                ))}
              </select>
            )}
          </Field>
          <Field label={t('crmSales.tasks.dueDate')}>
            {(id) => (
              <TextInput id={id} type="date" required value={dueDate} onChange={setDueDate} />
            )}
          </Field>
        </FieldGrid>
      </form>
    </Modal>
  );
}

export const TaskRow: React.FC<{
  task: SalesTask;
  showSubject?: boolean;
  repName?: string;
}> = ({ task, showSubject, repName }) => {
  const { t } = useTranslation();
  const complete = useCompleteTask();
  const remove = useDeleteTask();
  const [editing, setEditing] = useState(false);
  const canEdit = canCrmPermission('crm:customers:edit');
  const canDelete = canCrmPermission('crm:customers:delete');
  const done = Boolean(task.completedAt);
  const href = task.type === 'call' ? telHref(task.phone) : undefined;
  const subject = task.dealTitle || task.companyName || task.leadName;
  return (
    <div className={`sales-task${done ? ' is-done' : ''}`}>
      <input
        type="checkbox"
        checked={done}
        aria-label={done ? t('crmSales.tasks.reopen') : t('crmSales.tasks.complete')}
        onChange={() =>
          task.id &&
          complete.mutate(
            { id: task.id, done: !done },
            done ? undefined : { onSuccess: () => askCallOutcome(task) }
          )
        }
      />
      <div className="sales-task-main">
        <div className="sales-task-title">
          {task.title}{' '}
          <span className="sales-badge">{t(`crmSales.taskType.${task.type ?? 'todo'}`)}</span>
        </div>
        <div className="sales-cell-sub">
          {showSubject && subject && (
            <>
              {task.dealId ? (
                <Link className="sales-link" to={`/crm/sales/deals/${task.dealId}`}>
                  {subject}
                </Link>
              ) : task.leadId ? (
                <Link className="sales-link" to={`/crm/sales/leads/${task.leadId}`}>
                  {subject}
                </Link>
              ) : (
                subject
              )}
              {' · '}
            </>
          )}
          {href && (
            <>
              <a className="sales-link" href={href}>
                <bdi dir="ltr">{task.phone}</bdi>
              </a>
              {' · '}
            </>
          )}
          {repName}
        </div>
      </div>
      <DueDate date={task.dueDate} />
      {canEdit && task.id && (
        <button
          type="button"
          className="sales-chip"
          aria-label={t('crmSales.tasks.edit')}
          disabled={remove.isPending}
          onClick={() => setEditing(true)}
        >
          <Pencil size={14} />
        </button>
      )}
      {canDelete && task.id && (
        <button
          type="button"
          className="sales-chip"
          disabled={remove.isPending}
          aria-label={t('crmSales.tasks.delete')}
          onClick={() => task.id && remove.mutate(task.id)}
        >
          <Trash2 size={12} />
        </button>
      )}
      {remove.isError && (
        <div role="alert" style={{ flexBasis: '100%' }}>
          {salesErrorMessage(remove.error, 'crmSales.errors.deleteTask')}
        </div>
      )}
      {editing && canEdit && <EditTaskModal task={task} onClose={() => setEditing(false)} />}
    </div>
  );
};

/** The open tasks of a lead or deal, all in one page: 200 is the most the server returns. */
function useSubjectTasks(subject: Subject, enabled = true) {
  const tasks = useTaskList({ scope: 'open', rep: 'all', due: '', ...subject }, 200, enabled);
  return { tasks, items: tasks.data?.pages.flatMap((page) => page.tasks ?? []) ?? [] };
}

export function LeadTaskReminder({ leadId }: { leadId: string }) {
  const { t } = useTranslation();
  const { tasks, items } = useSubjectTasks({ leadId });
  const [today, setToday] = useState(todayISO);
  useEffect(() => {
    const midnight = new Date();
    midnight.setHours(24, 0, 0, 0);
    const timer = window.setTimeout(() => setToday(todayISO()), midnight.getTime() - Date.now());
    return () => window.clearTimeout(timer);
  }, [today]);
  const due = items.filter((task) => task.dueDate === today && !task.completedAt);
  if (tasks.isPlaceholderData || !due.length) return null;
  return (
    <div className="sales-banner" role="status">
      <CalendarClock size={16} aria-hidden="true" />
      <div style={{ overflowWrap: 'anywhere' }}>
        <strong>{t('crmSales.tasks.counts.today')}</strong>
        {due.map((task) => (
          <div key={task.id}>{task.title || t(`crmSales.taskType.${task.type}`)}</div>
        ))}
      </div>
    </div>
  );
}

/** Open tasks for a lead or deal, with a quick way to add one. */
export const SubjectTasks: React.FC<{ subject: Subject }> = ({ subject }) => {
  const { t } = useTranslation();
  const names = useRepNames();
  const { tasks, items } = useSubjectTasks(subject);
  const create = useCreateTask();
  const [title, setTitle] = useState('');
  const [type, setType] = useState<TaskType>('call');
  const [dueDate, setDueDate] = useState(addDaysISO(1));

  const add = (event: React.FormEvent): void => {
    event.preventDefault();
    create.mutate(
      { ...subject, title: title.trim() || t(`crmSales.taskType.${type}`), type, dueDate },
      { onSuccess: () => setTitle('') }
    );
  };

  return (
    <section className="sales-panel" aria-label={t('crmSales.tasks.title')}>
      <TaskActionsGuide enabled={items.length > 0}>
        <h2>{t('crmSales.tasks.title')}</h2>
      </TaskActionsGuide>
      {items.length === 0 ? (
        <p className="sales-muted" style={{ margin: 0, fontSize: 13 }}>
          {tasks.isPending ? t('crmSales.common.loading') : t('crmSales.tasks.noneOpen')}
        </p>
      ) : (
        <div>
          {items.map((task) => (
            <TaskRow key={task.id} task={task} repName={names.get(task.assignedTo ?? '')} />
          ))}
        </div>
      )}
      <form onSubmit={add} className="sales-filters">
        <input
          className="sales-input"
          style={{ flex: '1 1 140px' }}
          aria-label={t('crmSales.tasks.newTitle')}
          placeholder={t('crmSales.tasks.newTitle')}
          value={title}
          onChange={(event) => setTitle(event.target.value)}
        />
        <select
          className="sales-select"
          aria-label={t('crmSales.tasks.type')}
          value={type}
          onChange={(event) => setType(event.target.value as TaskType)}
        >
          {TASK_TYPES.map((item) => (
            <option key={item} value={item}>
              {t(`crmSales.taskType.${item}`)}
            </option>
          ))}
        </select>
        <input
          type="date"
          className="sales-input"
          aria-label={t('crmSales.tasks.dueDate')}
          value={dueDate}
          onChange={(event) => setDueDate(event.target.value)}
        />
        <GuideBeside
          guide="crm.tasks.create"
          enabled={canCrmPermission('crm:customers:create')}
          className="min-h-11 gap-4 pe-4"
        >
          <Button type="submit" variant="outline" disabled={create.isPending || !dueDate}>
            <Check size={13} />
            {t('crmSales.tasks.add')}
          </Button>
        </GuideBeside>
      </form>
    </section>
  );
};

export function TaskActionsGuide({
  enabled,
  children,
}: {
  enabled: boolean;
  children: React.ReactNode;
}) {
  return (
    <GuideBeside
      guide="crm.tasks.actions"
      enabled={
        enabled &&
        (canCrmPermission('crm:customers:edit') || canCrmPermission('crm:customers:delete'))
      }
      className="gap-4 pe-5 min-h-11"
    >
      {children}
    </GuideBeside>
  );
}
