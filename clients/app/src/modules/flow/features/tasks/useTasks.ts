import { getOneKitErrorMessage, unwrap } from '@voxire/api';
import { useQuery, useQueries, useMutation, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import i18next from '../../shared/services/i18next';
import { flowApi, ApiAttachment, ApiTask } from '../../shared/services/flowApi';
import type {
  ApiImportTaskRow,
  ApiTaskDetail,
  ApiTaskFieldValueInput,
} from '../../shared/services/flowApi';
import { unwrapListResponse } from '../../shared/lib/unwrapListResponse';
import { appendUnseen } from '../../shared/lib/appendUnseen';
import { fetchAllMyTasks } from './useMyIssues';
import { invalidateTaskProgress } from '../../shared/lib/invalidateTaskProgress';
import { isConflict } from '../../shared/lib/isConflict';
import { invalidatePlanning } from '../cycles/useCycles';

const t = (key: string, opts?: Record<string, unknown>): string => i18next.t(key, opts) as string;

type TaskListParams = {
  projectId?: string;
  status?: ApiTask['status'];
  assigneeId?: string;
  activeOnly?: boolean;
  compact?: boolean;
};

export async function fetchAllTasks(params: TaskListParams): Promise<ApiTask[]> {
  const all: ApiTask[] = [];
  for (let page = 1; ; page += 1) {
    const res = await unwrap(flowApi.getTasks({ ...params, page, limit: 500 }));
    const rows = unwrapListResponse<ApiTask>(res, 'tasks');
    appendUnseen(all, rows);
    const pagination = Array.isArray(res) ? undefined : res.pagination;
    const hasNext =
      pagination?.hasNext ?? (pagination?.total !== undefined && pagination.total > all.length);
    if (!hasNext || rows.length === 0) return all;
  }
}

export function useTasks(params: {
  projectId?: string;
  status?: ApiTask['status'];
  assigneeId?: string;
  activeOnly?: boolean;
  compact?: boolean;
}) {
  return useQuery<ApiTask[]>({
    queryKey: ['tasks', params],
    queryFn: async () => {
      return fetchAllTasks(params);
    },
    staleTime: 5 * 60 * 1000,
    gcTime: 30 * 60 * 1000,
  });
}

export function useMyTasks() {
  return useQuery<ApiTask[]>({
    queryKey: ['my-tasks'],
    queryFn: fetchAllMyTasks,
  });
}

export function useTaskDetail(id: string | undefined) {
  return useQuery({
    queryKey: ['task', id],
    queryFn: () => unwrap(flowApi.getTaskDetail(id!)),
    enabled: !!id,
  });
}

/**
 * Task details for exactly the ids a list query did not return.
 *
 * The bulk-edit selection is global, but the business-wide task list is a
 * single page (the server caps it), so a task selected on a project board
 * beyond that page is absent from it. Resolving those ids individually
 * completes the selection without the caller having to page the whole
 * business. Shares `['task', id]` with useTaskDetail/useTask.
 */
export function useTaskDetails(ids: string[]) {
  return useQueries({
    queries: ids.map((id) => ({
      queryKey: ['task', id],
      queryFn: async (): Promise<ApiTaskDetail> => unwrap(flowApi.getTaskDetail(id)),
    })),
  });
}

/**
 * The toast for a task that was not added. The server answers 409 only for a
 * project in the recycle bin.
 */
export function newTaskFailure(error: unknown, failedKey: string): string {
  return isConflict(error) ? 'flowToasts.task.projectInBin' : failedKey;
}

/** The server never copies a CRM follow-up: the copy would have no lead or deal. */
function isFollowUpCopy(error: unknown): boolean {
  return isConflict(error) && getOneKitErrorMessage(error, '').includes('CRM follow-up');
}

export function useCreateTask() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (data: {
      // projectId is optional: the backend resolves the caller's auto-created
      // Inbox project when it is omitted (quick-create from My Tasks).
      projectId?: string;
      sectionId?: string;
      title: string;
      description?: string;
      status?: ApiTask['status'];
      priority?: ApiTask['priority'];
      assigneeId?: string;
      dueDate?: string;
      effortMinutes?: number;
      estimatedHours?: number;
      labels?: string[];
      milestoneId?: string;
      fieldValues?: ApiTaskFieldValueInput[];
      parentTaskId?: string;
      taskType?: string;
      epicColor?: string;
      cycleId?: string;
      storyPoints?: number;
      clientKey?: string;
    }) => {
      return unwrap(flowApi.createTask(data));
    },
    // A create is never repeated on its own: a request that timed out may
    // still have made the task.
    retry: false,
    onSuccess: () => {
      invalidateTaskProgress(qc);
    },
    onError: (error) => toast.error(t(newTaskFailure(error, 'flowToasts.task.createFailed'))),
  });
}

/** `failedKey` names the error toast, so the Archive page can say "restore". */
export function useUpdateTask(failedKey = 'flowToasts.task.updateFailed') {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, data }: { id: string; data: Partial<ApiTask> }) => {
      return unwrap(flowApi.updateTask(id, data)).then(() => {});
    },
    onSuccess: () => {
      invalidateTaskProgress(qc);
      qc.invalidateQueries({ queryKey: ['planned-workload'] });
    },
    onError: (error, { data }) => {
      const refused = data.archived !== undefined && isConflict(error);
      const reason = data.archived ? 'followUpOpen' : 'restoreProjectFirst';
      toast.error(t(refused ? `flowToasts.task.${reason}` : failedKey));
    },
  });
}

/** `failedKey` names the error toast, so a subtask row can say "subtask". */
export function useDeleteTask(failedKey = 'flowToasts.task.deleteFailed') {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => {
      return unwrap(flowApi.deleteTask(id));
    },
    onSuccess: () => {
      invalidateTaskProgress(qc);
    },
    onError: () => toast.error(t(failedKey)),
  });
}

/**
 * Moves a task under an epic or a task, or to the top level with an empty
 * parentId. The server enforces the hierarchy and answers a refused move with
 * its rule, which is shown as is.
 */
export function useSetTaskParent() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ taskId, parentId }: { taskId: string; parentId: string }) =>
      unwrap(flowApi.setTaskParent(taskId, parentId)),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['tasks'] });
      qc.invalidateQueries({ queryKey: ['epic-rollups'] });
      qc.invalidateQueries({ queryKey: ['my-tasks'] });
      qc.invalidateQueries({ queryKey: ['task'] });
    },
    onError: () => toast.error(t('flowToasts.task.parentFailed')),
  });
}

/**
 * Every epic of a project with its progress numbers. Not keyed under 'tasks':
 * the board's optimistic move rewrites every ['tasks', ...] entry as a task
 * list. Task writes that change progress invalidate it by name instead, and it
 * is refetched whenever a view showing it mounts.
 */
export function useEpicRollups(projectId: string | undefined) {
  return useQuery({
    queryKey: ['epic-rollups', projectId],
    queryFn: async () => (await unwrap(flowApi.listEpicRollups(projectId!))).epics ?? [],
    enabled: !!projectId,
    staleTime: 0,
  });
}

export function useTaskAttachments(taskId: string | undefined) {
  return useQuery<{ attachments: ApiAttachment[] }>({
    queryKey: ['task-attachments', taskId],
    queryFn: async () => unwrap(flowApi.getAttachments(taskId!)),
    enabled: !!taskId,
  });
}

export function useAddAttachment() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      taskId,
      name,
      size,
      mime,
      url,
    }: {
      taskId: string;
      name: string;
      size: number;
      mime: string;
      url?: string;
    }) => unwrap(flowApi.addAttachment(taskId, { name, size, mime, url })),
    onSuccess: (_data, variables) => {
      const taskKey = String(variables.taskId);
      qc.invalidateQueries({ queryKey: ['task', taskKey] });
      qc.invalidateQueries({ queryKey: ['task-attachments', taskKey] });
      qc.invalidateQueries({ queryKey: ['tasks'] });
      qc.invalidateQueries({ queryKey: ['my-tasks'] });
      qc.invalidateQueries({ queryKey: ['projects'] });
      qc.invalidateQueries({ queryKey: ['projects-v2'] });
    },
    onError: () => toast.error(t('flowToasts.attachment.addFailed')),
  });
}

export function useRemoveAttachment() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ taskId, attachmentId }: { taskId: string; attachmentId: string }) =>
      unwrap(flowApi.removeAttachment(taskId, attachmentId)),
    onSuccess: (_data, variables) => {
      const taskKey = String(variables.taskId);
      qc.invalidateQueries({ queryKey: ['task', taskKey] });
      qc.invalidateQueries({ queryKey: ['task-attachments', taskKey] });
      qc.invalidateQueries({ queryKey: ['tasks'] });
      qc.invalidateQueries({ queryKey: ['my-tasks'] });
      qc.invalidateQueries({ queryKey: ['projects'] });
      qc.invalidateQueries({ queryKey: ['projects-v2'] });
    },
    onError: () => toast.error(t('flowToasts.attachment.removeFailed')),
  });
}

export function useUpdateTaskStatus() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, status }: { id: string; status: ApiTask['status'] }) => {
      return unwrap(flowApi.updateTaskStatus(id, status));
    },
    onSuccess: () => {
      invalidateTaskProgress(qc);
    },
    onError: () => toast.error(t('flowToasts.task.statusUpdateFailed')),
  });
}

// Bulk operations: report partial-success accurately and ALWAYS
// invalidate caches on settle, so items that did succeed don't show
// stale state when one item in the batch fails.
type BulkResult = {
  ok: number;
  failed: number;
  /** How many of the failed ones the server refused because of what is already there. */
  refused: number;
  /** The items that were saved. */
  saved: string[];
};

async function bulkSettle(
  items: string[],
  op: (item: string) => Promise<unknown>
): Promise<BulkResult> {
  const results = await Promise.allSettled(items.map((item) => op(item)));
  const saved = items.filter((_, index) => results[index]?.status === 'fulfilled');
  const refused = results.filter((r) => r.status === 'rejected' && isConflict(r.reason)).length;
  return { ok: saved.length, failed: items.length - saved.length, refused, saved };
}

function reportBulk(result: BulkResult, successKey: string, failKey: string) {
  if (result.failed === 0) {
    toast.success(t(successKey, { count: result.ok }));
  } else if (result.ok === 0) {
    toast.error(t(failKey));
  } else {
    toast.warning(
      `${result.ok} updated, ${result.failed} failed - refreshing the list to show current state.`
    );
  }
}

export function useBulkUpdateStatus() {
  const qc = useQueryClient();
  return useMutation<BulkResult, unknown, { ids: string[]; status: ApiTask['status'] }>({
    mutationFn: ({ ids, status }) =>
      bulkSettle(ids, (id) => unwrap(flowApi.updateTaskStatus(id, status))),
    onSettled: () => {
      invalidateTaskProgress(qc);
    },
    onSuccess: (res) =>
      reportBulk(res, 'flowToasts.task.bulkUpdated', 'flowToasts.task.bulkUpdateFailed'),
    onError: () => toast.error(t('flowToasts.task.bulkUpdateFailed')),
  });
}

export function useBulkUpdatePriority() {
  const qc = useQueryClient();
  return useMutation<BulkResult, unknown, { ids: string[]; priority: ApiTask['priority'] }>({
    mutationFn: ({ ids, priority }) =>
      bulkSettle(ids, (id) => unwrap(flowApi.updateTask(id, { priority }))),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ['tasks'] });
      qc.invalidateQueries({ queryKey: ['my-tasks'] });
      qc.invalidateQueries({ queryKey: ['projects'] });
      qc.invalidateQueries({ queryKey: ['projects-v2'] });
    },
    onSuccess: (res) =>
      reportBulk(res, 'flowToasts.task.bulkUpdated', 'flowToasts.task.bulkUpdateFailed'),
    onError: () => toast.error(t('flowToasts.task.bulkUpdateFailed')),
  });
}

/** Puts every task in one cycle; an empty cycleId sends them to the backlog. */
export function useBulkUpdateCycle() {
  const qc = useQueryClient();
  return useMutation<BulkResult, unknown, { ids: string[]; cycleId: string }>({
    mutationFn: ({ ids, cycleId }) =>
      bulkSettle(ids, (id) => unwrap(flowApi.updateTask(id, { cycleId }))),
    onSettled: () => invalidatePlanning(qc),
    onSuccess: (res) =>
      reportBulk(res, 'flowToasts.task.bulkUpdated', 'flowToasts.task.bulkUpdateFailed'),
    onError: () => toast.error(t('flowToasts.task.bulkUpdateFailed')),
  });
}

export function useBulkUpdateArchive() {
  const qc = useQueryClient();
  return useMutation<BulkResult, unknown, { ids: string[] }>({
    mutationFn: ({ ids }) =>
      bulkSettle(ids, (id) => unwrap(flowApi.updateTask(id, { archived: true }))),
    onSettled: () => {
      invalidateTaskProgress(qc);
    },
    onSuccess: (res) => {
      // The server refuses to archive a follow-up that is still open, and nothing else that way.
      if (res.refused > 0) {
        toast.error(t('flowToasts.task.bulkFollowUpsOpen', { count: res.refused }));
      }
      const failed = res.failed - res.refused;
      if (res.ok === 0 && failed === 0) return;
      reportBulk(
        { ...res, failed },
        'flowToasts.task.bulkUpdated',
        'flowToasts.task.bulkUpdateFailed'
      );
    },
    onError: () => toast.error(t('flowToasts.task.bulkUpdateFailed')),
  });
}

export function useBulkDelete() {
  const qc = useQueryClient();
  return useMutation<BulkResult, unknown, string[]>({
    mutationFn: (ids) => bulkSettle(ids, (id) => unwrap(flowApi.deleteTask(id))),
    onSettled: () => {
      invalidateTaskProgress(qc);
    },
    onSuccess: (res) =>
      reportBulk(res, 'flowToasts.task.bulkDeleted', 'flowToasts.task.bulkDeleteFailed'),
    onError: () => toast.error(t('flowToasts.task.bulkDeleteFailed')),
  });
}

export function useAddComment() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (data: { taskId: string; content: string }) => {
      return unwrap(flowApi.addComment(data)).then(() => {});
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['task'] });
      qc.invalidateQueries({ queryKey: ['tasks'] });
      qc.invalidateQueries({ queryKey: ['my-tasks'] });
      qc.invalidateQueries({ queryKey: ['projects'] });
      qc.invalidateQueries({ queryKey: ['projects-v2'] });
    },
    onError: () => toast.error(t('flowToasts.comment.postFailed')),
  });
}

export function useUpdateComment() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (data: { id: string; content: string }) => {
      return unwrap(flowApi.updateComment(data)).then(() => {});
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['task'] });
    },
    onError: () => toast.error(t('flowToasts.comment.editFailed')),
  });
}

export function useAddSubtask() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ taskId, title }: { taskId: string; title: string }) => {
      return unwrap(flowApi.createSubtask(taskId, { title })).then(() => {});
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['task'] });
      qc.invalidateQueries({ queryKey: ['tasks'] });
      qc.invalidateQueries({ queryKey: ['epic-rollups'] });
      qc.invalidateQueries({ queryKey: ['my-tasks'] });
      qc.invalidateQueries({ queryKey: ['projects'] });
      qc.invalidateQueries({ queryKey: ['projects-v2'] });
    },
    onError: (error) => toast.error(t(newTaskFailure(error, 'flowToasts.subtask.addFailed'))),
  });
}

export function useToggleSubtask() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, completed }: { id: string; completed: boolean }) =>
      unwrap(flowApi.updateTask(id, { status: completed ? 'todo' : 'done' })).then(() => {}),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['task'] });
      qc.invalidateQueries({ queryKey: ['tasks'] });
      qc.invalidateQueries({ queryKey: ['epic-rollups'] });
      qc.invalidateQueries({ queryKey: ['my-tasks'] });
      qc.invalidateQueries({ queryKey: ['projects'] });
      qc.invalidateQueries({ queryKey: ['projects-v2'] });
    },
    onError: () => toast.error(t('flowToasts.subtask.updateFailed')),
  });
}

/** Duplicates a task; the copy lands in the same project (T-343). */
export function useDuplicateTask() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, title }: { id: string; title?: string }) =>
      unwrap(flowApi.duplicateTask(id, title)),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['tasks'] });
      qc.invalidateQueries({ queryKey: ['my-tasks'] });
      qc.invalidateQueries({ queryKey: ['projects-v2'] });
      qc.invalidateQueries({ queryKey: ['milestones'] });
      qc.invalidateQueries({ queryKey: ['epic-rollups'] });
    },
    onError: (error) => {
      const reason = isFollowUpCopy(error)
        ? 'flowToasts.task.followUpDuplicate'
        : newTaskFailure(error, 'flowToasts.task.duplicateFailed');
      toast.error(t(reason));
    },
  });
}

/** Imports rows into a project in one request (T-343). */
export function useImportTasks() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ projectId, rows }: { projectId: string; rows: ApiImportTaskRow[] }) =>
      unwrap(flowApi.importTasks(projectId, rows)),
    onSuccess: (res) => {
      if ((res.created ?? 0) > 0) {
        qc.invalidateQueries({ queryKey: ['tasks'] });
        qc.invalidateQueries({ queryKey: ['my-tasks'] });
        qc.invalidateQueries({ queryKey: ['projects-v2'] });
      }
    },
  });
}
