import type {
  EpicRollup,
  FlowTask as ContractTask,
  TaskRelationGroup as ContractRelationGroup,
} from '@voxire/voxie/flow/task/v2/types';
import type { Status as ContractStatus } from '@voxire/voxie/flow/status/v2/types';
import type { Field as ContractField } from '@voxire/voxie/flow/field/v2/types';

import { oneKitResult } from '@voxire/api';
import {
  businessClient,
  notificationClient,
  settingClient,
  userClient,
  projectV2,
  taskV2,
  labelV2,
  viewV2,
  insightsV2,
  milestoneV2,
  cycleV2,
  statusClient,
  fieldClient,
} from '../lib/clients';

// -- Types ----------------------------------------------------------------

export interface ApiNotification {
  id: string;
  type: 'assigned' | 'mention' | 'comment' | 'status_change' | 'due_soon';
  title: string;
  description: string;
  taskId?: string;
  taskTitle: string;
  actorInitials: string;
  project: string;
  projectColor: string;
  read: boolean;
  timestamp: string;
}

export interface ApiUserSettings {
  taskAssigned: boolean;
  taskComments: boolean;
  mentions: boolean;
  statusChanges: boolean;
  weeklyDigest: boolean;
  emailNotifications: boolean;
  sidebarPreferences?: string;
}

export interface ApiBusinessSummary {
  id: string | number;
  name: string;
  isActive?: boolean;
}

export interface ApiProject {
  id: string;
  name: string;
  color: string;
  description?: string;
  icon?: string;
  status?: string;
  startDate?: string;
  dueDate?: string;
  taskCount: number;
  completedCount: number;
  memberAvatars: string[];
  ownerId?: string;
  // Per-caller projection from flow.project.v2: set only when the caller sees
  // the project through the dept-manager proxy rather than as creator, owner or
  // member. Optional because the v1 shape has no such field.
  visibleViaReport?: boolean;
  // Stamped when the project is archived. purgeAt is the scheduled permanent
  // deletion, computed server-side from the business's retention setting, and
  // ruling P3 requires it to be stated explicitly rather than described as
  // "when retention expires".
  archivedAt?: string;
  purgeAt?: string;
}

export type ProjectUpdate = Partial<{
  name: string;
  color: string;
  description: string;
  icon: string;
  status: string;
  startDate: string;
  dueDate: string;
}>;

export interface ApiPagination {
  page?: number;
  limit?: number;
  total?: number;
  totalPages?: number;
  hasNext?: boolean;
  hasPrev?: boolean;
}

export interface ApiTask {
  id: string;
  projectId: string;
  title: string;
  description?: string;
  status: 'todo' | 'in_progress' | 'in_review' | 'done' | 'cancelled' | 'backlog';
  priority: 'urgent' | 'high' | 'medium' | 'low' | 'no_priority';
  assignee: string;
  assigneeName?: ContractTask['assigneeName'];
  assigneeId?: string;
  assigneeInitials: string;
  // Who created the task. The detail read passes the wire task through, so the
  // value is already there; pinned to the contract like archived below.
  reporterId?: ContractTask['reporterId'];
  dueDate: string;
  // Read and written. flow.task.v2 carries start_date on FlowTask and on
  // UpdateTaskBody, onion's list and detail reads select and map it, and the
  // generated client decodes it to `startDate`. A note here used to say the
  // response never populated it; that predates the v2 task reads. Absent means
  // no start date (omitempty). Pinned to the contract like `archived` below.
  startDate?: ContractTask['startDate'];
  subtaskCount: number;
  completedSubtasks?: number;
  commentCount?: number;
  attachmentCount?: number;
  projectName: string;
  estimate?: number;
  estimatedHours?: number | null;
  actualHours?: number | null;
  // Pinned to the generated contract rather than re-declared. ApiTask is
  // hand-rolled and drifts from the wire (see apiTaskToTask on the numeric
  // ids); swapping the whole interface for the generated Task is the Phase 3
  // migration, but `archived` is the field this archive work turns on, so it
  // tracks voxie directly - if the contract drops it or makes it required,
  // this file stops compiling instead of silently disagreeing.
  archived?: ContractTask['archived'];
  // F-A: the custom status (flow.status.v2) applied to this task, if any.
  // Absent means the task is on its built-in string status alone. Pinned to
  // the generated contract for the same reason as archived above.
  statusId?: ContractTask['statusId'];
  statusName?: ContractTask['statusName'];
  statusColor?: ContractTask['statusColor'];
  identifier?: string;
  createdAt?: string;
  updatedAt?: string;
  completedAt?: ContractTask['completedAt'];
  labels?: string[];
  dependencies?: string[];
  // True while at least one task blocking this one is open. Both are omitted
  // on the wire when false or zero.
  blocked?: ContractTask['blocked'];
  blockerCount?: ContractTask['blockerCount'];
  // Worst CI state of the task's open pull requests (T-376); absent when none
  // has checks.
  prChecksState?: ContractTask['prChecksState'];
  // The release that shipped the task (T-378); absent until one does.
  releasedVersion?: ContractTask['releasedVersion'];
  releasedAt?: ContractTask['releasedAt'];
  releasedAsVersion?: ContractTask['releasedAsVersion'];
  sectionId?: string;
  cycleId?: string;
  cycleName?: ContractTask['cycleName'];
  // Position inside the task's cycle, or inside the unplanned backlog when it
  // has no cycle. int64 on the wire, so a string; absent when never placed.
  planRank?: ContractTask['planRank'];
  milestoneId?: string;
  // T-573 hierarchy, pinned to the contract like archived above. parentTaskId
  // is set only on a subtask; a task under an epic carries epicId instead, and
  // a subtask reports its parent's epic. On an epic, epicColor is its own.
  parentTaskId?: ContractTask['parentTaskId'];
  taskType?: ContractTask['taskType'];
  epicId?: ContractTask['epicId'];
  epicTitle?: ContractTask['epicTitle'];
  epicColor?: ContractTask['epicColor'];
  // UI-only fields stored in local store
  effortMinutes?: number;
  storyPoints?: ContractTask['storyPoints'];
  waitingOn?: string;
  decisionNote?: string;
  focusPin?: boolean;
  // The CRM task behind a follow-up, for people who may see customers.
  crmTask?: ContractTask['crmTask'];
  // Custom field values keyed by field id. Pinned to the contract like
  // archived above, so a wire change fails here instead of drifting.
  fieldValues?: ContractTask['fieldValues'];
}

/**
 * One epic's progress. The counts are int32 on the wire, so they arrive as
 * numbers; absent means zero (omitempty).
 */
export type ApiEpicRollup = EpicRollup;

export interface ApiLabel {
  id: number;
  name: string;
  color: string;
  createdAt: string;
}

export interface ApiStatus {
  id: string;
  projectId: string;
  name: string;
  bucket: 'backlog' | 'active' | 'done' | 'cancelled';
  legacyStatus: string;
  color: string;
  sortOrder: number;
  isDefault: boolean;
  createdAt: string;
}

// The wire omits zero and false (sort_order 0, is_default false), so every
// status is normalised here: a missing sortOrder sorted the first status last.
export function toApiStatus(s: ContractStatus): ApiStatus {
  return {
    id: String(s.id ?? ''),
    projectId: String(s.projectId ?? ''),
    name: s.name ?? '',
    bucket: (s.bucket ?? 'active') as ApiStatus['bucket'],
    legacyStatus: s.legacyStatus ?? '',
    color: s.color ?? '',
    sortOrder: s.sortOrder ?? 0,
    isDefault: s.isDefault ?? false,
    createdAt: s.createdAt ?? '',
  };
}

const toApiStatuses = (list: ContractStatus[] | undefined): ApiStatus[] =>
  (list ?? []).map(toApiStatus);

export type ApiFieldType =
  'text' | 'number' | 'date' | 'select' | 'multi_select' | 'person' | 'url' | 'checkbox';

export interface ApiFieldOption {
  id: string;
  label: string;
  color: string;
}

/** A project's custom field (flow.field.v2). */
export interface ApiField {
  id: string;
  projectId: string;
  name: string;
  type: ApiFieldType;
  options: ApiFieldOption[];
  required: boolean;
  defaultValue: string;
  defaultValues: string[];
  sortOrder: number;
  /** How many tasks hold a value; only listFields fills it. */
  valueCount: number;
}

/** A task's value for one field: `value` for single-value types, `values` for multi_select and person. */
export interface ApiTaskFieldValue {
  value?: string;
  values?: string[];
}

export interface ApiTaskFieldValueInput extends ApiTaskFieldValue {
  fieldId: string;
}

export interface ApiFieldInput {
  name: string;
  options: { id?: string; label: string; color?: string }[];
  required: boolean;
  defaultValue: string;
  defaultValues: string[];
}

// The wire omits zero, false and empty lists, so every field is normalised
// here: a missing `required` is false, not undefined.
export function toApiField(f: ContractField): ApiField {
  return {
    id: String(f.id ?? ''),
    projectId: String(f.projectId ?? ''),
    name: f.name ?? '',
    type: (f.type ?? 'text') as ApiFieldType,
    options: (f.options ?? []).map((o) => ({
      id: o.id ?? '',
      label: o.label,
      color: o.color ?? '',
    })),
    required: f.required ?? false,
    defaultValue: f.defaultValue ?? '',
    defaultValues: f.defaultValues ?? [],
    sortOrder: f.sortOrder ?? 0,
    valueCount: f.valueCount ?? 0,
  };
}

const toApiFields = (list: ContractField[] | undefined): ApiField[] => (list ?? []).map(toApiField);

/** One entry of the workspace status template that new projects copy. */
export interface ApiStatusTemplateItem {
  name: string;
  bucket: ApiStatus['bucket'];
  legacyStatus?: string;
  color?: string;
  sortOrder?: number;
}

export interface ApiMilestone {
  id: string;
  projectId: string;
  name: string;
  targetDate: string;
  progress: number;
  computedProgress: number;
  doneCount: number;
  taskCount: number;
  overdueCount?: number;
  status: 'planning' | 'active' | 'at_risk' | 'completed';
  description?: string;
  project?: { name: string; color: string };
}

export interface ApiTaskTemplate {
  id: string;
  projectId: string;
  taskType: string;
  body: string;
  updatedAt?: string;
}

export interface ApiImportTaskRow {
  title: string;
  description?: string;
  assigneeId?: string;
  dueDate?: string;
  priority?: string;
  effortMinutes?: number;
  sectionId?: string;
  subtasks?: string[];
}

export interface ApiImportRowError {
  row?: number;
  message?: string;
}

export interface ApiCycleTotals {
  backlog?: number;
  active?: number;
  done?: number;
  cancelled?: number;
}

export interface ApiCycleCarryOver {
  fromCycleId?: string;
  fromCycleName?: string;
  taskIds?: string[];
}

export interface ApiCycle {
  id: string;
  projectId?: string;
  name: string;
  startDate: string;
  endDate: string;
  status: 'upcoming' | 'active' | 'completed';
  scope: number;
  completed: number;
  // Planning fields (T-570). The wire omits zero and empty values, so every
  // one of these can be absent.
  goal?: string;
  startedAt?: string;
  completedAt?: string;
  totals?: ApiCycleTotals;
  estimateMinutes?: number;
  carriedOver?: ApiCycleCarryOver[];
  // Story points (T-381); omitted on the wire when zero.
  committedPoints?: number;
  completedPoints?: number;
  scopeAddedPoints?: number;
  scopeAddedCount?: number;
}

export interface ApiCycleMemberCapacity {
  userId?: string;
  name?: string;
  workingDays?: number;
  leaveDays?: number;
  availableMinutes?: number;
  committedMinutes?: number;
  taskCount?: number;
}

export interface ApiCycleCapacity {
  members?: ApiCycleMemberCapacity[];
  leaveApplied?: boolean;
  minutesPerDay?: number;
  unassignedMinutes?: number;
  unassignedCount?: number;
}

/** A task completing its cycle needs a decision for. False and empty are omitted. */
export interface ApiUnfinishedCycleTask {
  taskId: string;
  title?: string;
  /** Set when the task is a subtask. */
  parentTitle?: string;
  archived?: boolean;
}

/** What happens to one unfinished task when its cycle is completed. */
export interface ApiCycleTaskDecision {
  taskId: string;
  decision: 'move' | 'backlog' | 'cancel';
  toCycleId?: string;
}

export interface ApiProjectColumn {
  /**
   * An int64 on the wire (flow/project/v2 `id: int64`), so a JSON number.
   *
   * This was annotated `string`, which the contract and the backend handler's
   * `Id int64` both contradict, and which hid a real defect: comparing it to a
   * task's stringified `sectionId` matched `"5"` against `5` - always false -
   * so every task fell out of its column. Callers that need a string key for
   * the board's grouping or for the request payload coerce explicitly.
   */
  id: number;
  projectId: string;
  name: string;
  color: string;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
}

export interface ApiView {
  id: string;
  name: string;
  icon: string;
  // App-facing shape. The wire contract (flow/view/v1) encodes this as a JSON
  // string - see toViewPayload/toViewUpdatePayload for the encode side and
  // decodeApiView for the decode side.
  filters: Record<string, unknown>;
  groupBy?: string;
  sortBy?: string;
  sortDir?: string;
  visibility?: 'shared' | 'private';
}

export interface ApiInsights {
  velocity: { cycle: string; completed: number; total: number; completionRate: number }[];
  burndown: { day: number; ideal: number; actual: number }[];
  cycleTime: number;
  timeByMember: { id: string; name: string; hours: number }[];
  throughput: { week: string; completed: number }[];
  totalTasks: number;
  doneTasks: number;
}

export interface ApiTeamWorkload {
  id: string;
  name: string;
  initials: string;
  capacity: number;
  assignedHours: number;
  load: number;
  tasks: ApiTask[];
}

export interface ApiRoadmap {
  id: string;
  name: string;
  color: string;
  startDate: string;
  targetDate: string;
  progress: number;
  tasks: ApiTask[];
  doneCount: number;
  description?: string;
  memberAvatars?: string[];
  taskCount?: number;
}

/**
 * The UI models "no priority" as `no_priority`, but `flow_tasks.priority` is
 * `enum('none','low','medium','high','urgent')` and the contract types the
 * field as a plain string, so `no_priority` reaches SQL unvalidated and the
 * write fails with a 500 rather than a 400. Map it at the boundary on the way
 * out; `apiTaskToTask` already normalises `none` back to `no_priority` on the
 * way in.
 */
export type WirePriority = 'none' | 'low' | 'medium' | 'high' | 'urgent';

export const toWirePriority = (priority: ApiTask['priority']): WirePriority =>
  priority === 'no_priority' ? 'none' : priority;

/**
 * The value `flow_projects.icon` actually holds.
 *
 * Every reader in Flow treats this column as a glyph and falls back to this
 * same character, and the backend seeds personal projects with a glyph too. In
 * the dev database 2322 of ~2354 rows hold this exact value and 18 hold '\u2705';
 * the only rows holding anything else are the ten Flow itself corrupted by
 * writing lucide component names here ('folder', 'rocket', 'globe', 'flask',
 * 'building-2'), which then render as those words.
 *
 * `icon` is `@required` on both the create and the update body, so a writer
 * cannot decline to send one, which is why this is a constant rather than an
 * omission. #1085 proposes moving the whole convention to lucide names; doing
 * that needs those 2340 rows migrated, so it is not settled here.
 */
export const DEFAULT_PROJECT_ICON = '\u{1F4CB}';

const toTaskCreatePayload = (data: {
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
}) => ({
  // OneKit-generated contracts wire-encode int64 fields as JSON strings, even
  // the personal-workspace/project sentinel value 0 - never send a bare number.
  project_id: String(data.projectId ? Number(data.projectId) : 0),
  section_id: data.sectionId,
  title: data.title,
  description: data.description ?? '',
  priority: toWirePriority(data.priority ?? 'medium'),
  assignee_id: data.assigneeId ? String(Number(data.assigneeId)) : undefined,
  due_date: data.dueDate ?? '',
  start_date: '',
  status: data.status,
  effort_minutes: data.effortMinutes,
  estimated_hours:
    data.estimatedHours ?? (data.effortMinutes !== undefined ? data.effortMinutes / 60 : undefined),
  labels: data.labels?.map((label) => String(Number(label))),
});

const toMilestoneUpdatePayload = (data: Partial<ApiMilestone>) => ({
  name: data.name,
  description: data.description,
  status: data.status,
  targetDate: data.targetDate,
});

const toCycleUpdatePayload = (data: Partial<ApiCycle>) => ({
  name: data.name,
  status: data.status,
  startDate: data.startDate,
  endDate: data.endDate,
  // Absent keeps the goal; an empty string clears it.
  goal: data.goal,
});

const toViewPayload = (data: Partial<ApiView>) => ({
  name: data.name,
  icon: data.icon,
  // The flow/view/v1 contract wire-encodes `filters` as a JSON string (the
  // .tsp model documents it as "JSON-encoded filter criteria"; the generated
  // wire struct field is `Filters string`) - sending the raw object fails
  // json.Unmarshal server-side and 400s on every request.
  filters: data.filters !== undefined ? JSON.stringify(data.filters) : undefined,
  groupBy: data.groupBy,
  sortBy: data.sortBy,
  sortDir: data.sortDir,
});

// Reverses toViewPayload's filters encoding. The backend always returns
// `filters` as the same JSON string it stores; parse it back into an object
// so the rest of the app can keep treating SavedView.filters as structured
// data. Tolerates an already-decoded object (defensive) and falls back to {}
// on missing/invalid data rather than throwing.
const decodeApiView = (view: ApiView): ApiView => {
  const raw = view.filters as unknown;
  let filters: Record<string, unknown> = {};
  if (raw && typeof raw === 'object') {
    filters = raw as Record<string, unknown>;
  } else if (typeof raw === 'string' && raw.length > 0) {
    try {
      filters = JSON.parse(raw) as Record<string, unknown>;
    } catch {
      filters = {};
    }
  }
  return { ...view, filters };
};

const toUserSettingsPayload = (data: ApiUserSettings) => {
  const source = data as ApiUserSettings & {
    task_assigned?: boolean;
    task_comments?: boolean;
    status_changes?: boolean;
    weekly_digest?: boolean;
    email_notifications?: boolean;
    sidebar_preferences?: string;
  };
  return {
    taskAssigned: data.taskAssigned ?? source.task_assigned,
    taskComments: data.taskComments ?? source.task_comments,
    mentions: data.mentions,
    statusChanges: data.statusChanges ?? source.status_changes,
    weeklyDigest: data.weeklyDigest ?? source.weekly_digest,
    emailNotifications: data.emailNotifications ?? source.email_notifications,
    sidebarPreferences: data.sidebarPreferences ?? source.sidebar_preferences,
  };
};

/**
 * A member's role on a single project, backed by the `flow_project_members.role`
 * enum. Distinct from the business-wide team role (`Member['role']` in flowStore),
 * which is company scoped and says nothing about a given project.
 *
 * The enum is admin|member|viewer. The API accepts the legacy "manager" alias
 * at its boundary but normalizes it to admin before persistence.
 */
export type FlowProjectRole = 'admin' | 'member' | 'viewer';

export interface ApiProjectMember {
  id: string;
  projectId: string;
  userId: string;
  name: string;
  email: string;
  role: FlowProjectRole;
  addedBy?: string;
  addedAt: string;
}

export interface ApiTaskActivity {
  id: number;
  taskId: number;
  userId: number;
  action: string;
  oldValue: string;
  newValue: string;
  createdAt: string;
}

export interface ApiTaskComment {
  id: string;
  taskId: string;
  userId: string;
  /** Display name resolved server-side from the author's profile. */
  actorName?: string;
  actorInitials?: string;
  content: string;
  isEdited: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface ApiSubtask {
  id: string;
  title: string;
  status: string;
  assigneeId?: string;
}

export interface ApiAttachment {
  id: string;
  taskId: string;
  name: string;
  url: string;
  size: number;
  uploadedBy: string;
  createdAt: string;
}

export interface ApiTimeLog {
  id: number;
  taskId: number;
  userId: number;
  /** The author's name in this business, empty when they are no longer in it. */
  actorName: string;
  actorInitials: string;
  durationMinutes: number;
  description: string;
  loggedAt: string;
  createdAt: string;
}

export interface ApiTaskDetail {
  /** Whether the reader may change the task, which its assignee can without being a member. */
  canEdit?: boolean;
  task: ApiTask;
  subtasks: ApiSubtask[];
  comments: ApiTaskComment[];
  activity: ApiTaskActivity[];
}

export type ApiRelationType = 'blocks' | 'relates' | 'duplicates' | 'clones';
export type ApiRelationDirection = 'outward' | 'inward';
/** A relation type read from one task's side, as one label key. */
export type ApiRelationKey =
  'blocks' | 'blocked_by' | 'relates_to' | 'duplicates' | 'duplicated_by' | 'clones' | 'cloned_by';

export interface ApiRelatedTask {
  relationId: string;
  taskId: string;
  identifier: string;
  title: string;
  projectId: string;
  projectName: string;
  status: string;
  statusName: string;
  statusColor: string;
  statusBucket: 'backlog' | 'active' | 'done' | 'cancelled';
  assigneeId?: string;
  assigneeName: string;
}

export interface ApiTaskRelationGroup {
  type: ApiRelationType;
  direction: ApiRelationDirection;
  relation: ApiRelationKey;
  tasks: ApiRelatedTask[];
}

// Every string on the wire is omitted when empty, so each is defaulted here
// and nothing downstream has to guard against undefined.
function toApiRelationGroups(groups: ContractRelationGroup[] | undefined): ApiTaskRelationGroup[] {
  return (groups ?? []).map((group) => ({
    type: (group.type ?? 'relates') as ApiRelationType,
    direction: (group.direction ?? 'outward') as ApiRelationDirection,
    relation: (group.relation ?? 'relates_to') as ApiRelationKey,
    tasks: (group.tasks ?? []).map((related) => ({
      relationId: String(related.relationId ?? ''),
      taskId: String(related.taskId ?? ''),
      identifier: related.identifier ?? `T-${related.taskId ?? ''}`,
      title: related.title ?? '',
      projectId: String(related.projectId ?? ''),
      projectName: related.projectName ?? '',
      status: related.status ?? 'todo',
      statusName: related.statusName ?? '',
      statusColor: related.statusColor ?? '',
      statusBucket: (related.statusBucket || 'backlog') as ApiRelatedTask['statusBucket'],
      assigneeId: related.assigneeId ? String(related.assigneeId) : undefined,
      assigneeName: related.assigneeName ?? '',
    })),
  }));
}

// -- API ------------------------------------------------------------------

function flowResult<T>(operation: () => Promise<unknown>) {
  return oneKitResult(operation).map((response) => response as T);
}

export const flowApi = {
  getMyBusinesses: () =>
    flowResult<{ businesses: ApiBusinessSummary[] }>(() => businessClient.listMyBusinesses({})),

  // -- Projects -----------------------------------------------------------

  // The sidebar's project list is business-scoped now. It has to be v2: a
  // project created through v2 is stored with workspace_id 0, and v1's
  // listProjects filters on `workspace_id = ?`, so a v1 list would never show a
  // newly created project. limit is the page cap the sidebar renders.
  getProjects: () =>
    flowResult<{ projects: ApiProject[] }>(() =>
      projectV2.listProjects({ status: '', visibility: '', q: '', page: 1, limit: 100 })
    ),

  // -- Project Columns ----------------------------------------------------

  getProjectColumns: (projectId: string, params: { page?: number; limit?: number } = {}) =>
    flowResult<{ columns: ApiProjectColumn[]; pagination?: ApiPagination }>(() =>
      projectV2.listProjectColumns({ projectId, ...params })
    ),

  // Columns move to v2 because the v2 requests carry no workspace_id at all:
  // the server derives it from the project rather than trusting a client echo,
  // which is what let the board keep a workspace id in its hand.
  createProjectColumn: (data: {
    project_id: string;
    name: string;
    color?: string;
    sort_order?: number;
  }) =>
    flowResult<{ column: ApiProjectColumn }>(() =>
      projectV2.createProjectColumn({
        projectId: data.project_id,
        name: data.name,
        color: data.color,
        sortOrder: data.sort_order,
      })
    ),

  updateProjectColumn: (data: { id: string; name: string; color?: string; sort_order?: number }) =>
    flowResult<{ message: string }>(() =>
      projectV2.updateProjectColumn({
        id: data.id,
        name: data.name,
        color: data.color,
        sortOrder: data.sort_order,
      })
    ),

  deleteProjectColumn: (id: string) =>
    flowResult<{ message: string }>(() => projectV2.deleteProjectColumn({ id })),

  /**
   * `orderedTaskIds` is the destination column's cards in their new order, the
   * moved one included. Sent, the server stores that order with the move;
   * omitted, only the column changes.
   */
  moveTaskToColumn: (taskId: string, columnId: string, orderedTaskIds?: readonly string[]) =>
    flowResult<{ message: string }>(() =>
      projectV2.moveTaskToColumn({
        taskId,
        columnId,
        ...(orderedTaskIds?.length ? { orderedTaskIds: [...orderedTaskIds] } : {}),
      })
    ),

  createProject: (data: {
    name: string;
    color?: string;
    description?: string;
    startDate?: string;
    dueDate?: string;
    visibility?: string;
    developerMode?: boolean;
  }) =>
    flowResult<{ project: ApiProject }>(() =>
      projectV2.createProject({
        name: data.name,
        // CreateProjectRequest still declares description as @required, and the
        // generated validator rejects "" for a required string, so an omitted
        // description has to travel as the '-' sentinel the rest of this file
        // uses. Sending '' 400s with "description is required".
        description: data.description ?? '-',
        icon: DEFAULT_PROJECT_ICON,
        // A literal, deliberately, and it must stay one: this value is
        // PERSISTED, so a CSS var() would be stored as the string
        // "var(--flow-...)" and read back as a colour no browser can paint.
        // #6366f1 is the last entry of PROJECT_COLORS, the palette the picker
        // offers, so the default is a colour the user could have chosen.
        color: data.color ?? '#6366f1',
        // visibility is optional in the contract and empty already means
        // private, but sending it explicitly keeps the default visible at the
        // call site rather than implied by omission.
        visibility: data.visibility ?? 'private',
        // An omitted date is an unset date. Never manufacture the Unix epoch,
        // which becomes a real project date once the backend persists it.
        startDate: data.startDate ?? '',
        dueDate: data.dueDate ?? '',
        developerMode: data.developerMode ?? false,
      })
    ),

  updateProject: (id: string, data: ProjectUpdate) =>
    // Project settings sends the current project snapshot together with the
    // edited fields because the backend PUT is a replacement update. Keeping
    // omitted values omitted here prevents a partial caller from inventing
    // placeholders or sentinel dates.
    flowResult<{ message: string }>(() =>
      projectV2.updateProject({
        id,
        body: {
          name: data.name ?? '-',
          description: data.description ?? '-',
          icon: data.icon ?? DEFAULT_PROJECT_ICON,
          // A literal, deliberately, and it must stay one: this value is
          // PERSISTED, so a CSS var() would be stored as the string
          // "var(--flow-...)" and read back as a colour no browser can paint.
          // #6366f1 is the last entry of PROJECT_COLORS, the palette the picker
          // offers, so the default is a colour the user could have chosen.
          color: data.color ?? '#6366f1',
          status: data.status ?? 'active',
          startDate: data.startDate ?? '',
          dueDate: data.dueDate ?? '',
        },
      })
    ),

  // Archives rather than deletes: v2 has no deleteProject. archiveProject moves
  // the project to the recycle bin with a purge_at stamp, so it stays restorable
  // until retention expires. The UI copy says so - it used to promise the
  // opposite ("cannot be restored").
  // The contract returns the archived project carrying purge_at, and says
  // clients should surface it wherever they show the archive confirmation.
  // Typing this as { message } discarded that, which is why the confirmation
  // could only speak vaguely about retention.
  archiveProject: (id: string) =>
    flowResult<{ project: ApiProject }>(() => projectV2.archiveProject({ id })),

  getProjectMembers: (projectId: string) =>
    flowResult<{ members: ApiProjectMember[] }>(() => projectV2.listProjectMembers({ projectId })),

  addProjectMember: (data: { project_id: number; user_id: number; role?: string }) =>
    flowResult(() =>
      projectV2.addProjectMember({
        projectId: String(data.project_id),
        userId: String(data.user_id),
        role: data.role ?? 'member',
      })
    ),

  inviteProjectMember: (data: { project_id: number; email: string; role: string }) =>
    flowResult(() =>
      projectV2.inviteProjectMember({
        projectId: String(data.project_id),
        email: data.email,
        role: data.role,
      })
    ),

  removeProjectMember: (data: { project_id: number; user_id: number }) =>
    flowResult(() =>
      projectV2.removeProjectMember({
        projectId: String(data.project_id),
        userId: String(data.user_id),
      })
    ),

  updateProjectMemberRole: (data: { project_id: number; user_id: number; role: string }) =>
    flowResult(() =>
      projectV2.updateProjectMemberRole({
        projectId: String(data.project_id),
        userId: String(data.user_id),
        role: data.role,
      })
    ),

  transferProjectOwnership: (data: { project_id: number; new_owner_id: number }) =>
    flowResult(() =>
      projectV2.transferProjectOwnership({
        projectId: String(data.project_id),
        newOwnerId: String(data.new_owner_id),
      })
    ),

  // -- Tasks --------------------------------------------------------------

  // v2 lists business-wide with project_id, status and assignee_id as optional
  // filters. activeOnly and compact were only ever collected into a local
  // object and dropped before the request; neither exists on either contract,
  // so they are gone rather than silently ignored.
  getTasks: (params: {
    projectId?: string;
    status?: ApiTask['status'];
    assigneeId?: string;
    page?: number;
    limit?: number;
  }) =>
    flowResult<{ tasks: ApiTask[]; pagination?: ApiPagination }>(() =>
      taskV2.listTasks({
        projectId: params.projectId,
        status: params.status ?? '',
        assigneeId: params.assigneeId,
        page: params.page ?? 1,
        limit: params.limit ?? 500,
      })
    ),

  getMyTasks: (params: { page?: number; limit?: number } = {}) =>
    flowResult<{ tasks: ApiTask[]; pagination?: ApiPagination }>(() => taskV2.getMyTasks(params)),

  // Get-or-create the caller's personal "My Tasks" project board and return its
  // ids. Backs the My Tasks landing — we redirect to its project board.
  getMyTasksProject: () => flowResult<{ projectId: string }>(() => taskV2.getMyTasksProject({})),

  searchTasks: (q: string) =>
    flowResult<{ tasks: ApiTask[] }>(() =>
      taskV2.searchTasks({ q, page: 1, limit: 50, sortBy: '', sortDir: '' })
    ),

  getTaskDetail: (id: string) => flowResult<ApiTaskDetail>(() => taskV2.getTaskDetail({ id })),

  // Backend: project_id is optional. When omitted, the handler resolves the
  // caller's auto-provisioned "Inbox" project in the target workspace
  // (services/onion/contexts/flow-workspaces). This powers quick-create from
  // My Tasks / the command bar where no project is selected.
  // v2 create: no workspace_id, and title is the only required field, which is
  // what lets quick-add post a task with nothing else filled in.
  createTask: (data: {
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
    /** An epic or a task: the new task goes under it (see setTaskParent). */
    parentTaskId?: string;
    taskType?: string;
    epicColor?: string;
    cycleId?: string;
    storyPoints?: number;
    /** Made once per submit, so a create sent twice returns the first task. */
    clientKey?: string;
  }) =>
    flowResult<{ task: ApiTask }>(() => {
      const payload = toTaskCreatePayload(data);
      return taskV2.createTask({
        projectId: payload.project_id,
        sectionId: payload.section_id,
        title: payload.title,
        description: payload.description,
        status: payload.status,
        effortMinutes: payload.effort_minutes,
        priority: payload.priority,
        assigneeId: payload.assignee_id,
        dueDate: payload.due_date,
        startDate: payload.start_date,
        estimatedHours: payload.estimated_hours,
        labels: payload.labels,
        milestoneId: data.milestoneId || undefined,
        fieldValues: data.fieldValues?.length ? data.fieldValues : undefined,
        parentTaskId: data.parentTaskId || undefined,
        taskType: data.taskType || undefined,
        epicColor: data.epicColor || undefined,
        cycleId: data.cycleId || undefined,
        storyPoints: data.storyPoints || undefined,
        clientKey: data.clientKey || undefined,
      });
    }),

  // Partial update: a key the caller did not supply must stay omitted. Undefined
  // keys are dropped before the request goes out, and onion leaves a column
  // untouched when its param arrives NULL (COALESCE(?, col)). Substituting a
  // placeholder is what previously overwrote every field the caller never
  // touched, rewriting a task's title to "-" on a priority-only edit, so do not
  // reintroduce `?? '-'` style defaults here.
  //
  // `archived` is load bearing in both directions: `false` is what un-archives a
  // task so it must be sent as `false`, while `undefined` must stay omitted.
  // Never collapse it to a truthiness check - flowApi.test pins both directions.
  updateTask: (id: string, data: Partial<ApiTask>) =>
    flowResult<{ message: string }>(() =>
      taskV2.updateTask({
        id,
        body: {
          sectionId: data.sectionId !== undefined ? data.sectionId || '0' : undefined,
          title: data.title,
          description: data.description,
          status: data.status,
          priority: data.priority !== undefined ? toWirePriority(data.priority) : undefined,
          assigneeId:
            data.assigneeId !== undefined
              ? data.assigneeId
                ? String(Number(data.assigneeId))
                : '0'
              : undefined,
          dueDate: data.dueDate,
          startDate: data.startDate,
          labels: data.labels?.map((l) => String(Number(l))),
          archived: data.archived,
          effortMinutes: data.effortMinutes,
          estimatedHours:
            data.estimatedHours ?? (data.estimate !== undefined ? data.estimate : undefined),
          focusPin: data.focusPin,
          waitingOn: data.waitingOn,
          decisionNote: data.decisionNote,
          // Empty string removes the task from its milestone ('0' on the wire).
          milestoneId: data.milestoneId !== undefined ? data.milestoneId || '0' : undefined,
          taskType: data.taskType || undefined,
          // An empty string clears an epic's colour, so it is sent as is.
          epicColor: data.epicColor,
          // Empty string moves the task to the top level ('0' on the wire).
          parentTaskId: data.parentTaskId !== undefined ? data.parentTaskId || '0' : undefined,
          // Empty string returns the task to the backlog ('0' on the wire).
          cycleId: data.cycleId !== undefined ? data.cycleId || '0' : undefined,
          // 0 clears the points.
          storyPoints: data.storyPoints,
        },
      })
    ),

  // detachedChildren counts the tasks a deleted epic left behind with no epic.
  deleteTask: (id: string) =>
    flowResult<{ message: string; detachedChildren?: number }>(() => taskV2.deleteTask({ id })),

  // Moves a task under an epic or a task in its project, or to the top level
  // when parentId is empty. The server enforces epic > task > subtask.
  setTaskParent: (id: string, parentId: string) =>
    flowResult<{ task: ApiTask }>(() =>
      taskV2.setTaskParent({ id, body: { parentId: parentId || undefined } })
    ),

  listEpicRollups: (projectId: string) =>
    flowResult<{ epics: ApiEpicRollup[] }>(() => taskV2.listEpicRollups({ projectId })),

  // A project's description templates, one per task type at most (T-380).
  listTaskTemplates: (projectId: string) =>
    flowResult<{ templates?: ApiTaskTemplate[] }>(() => taskV2.listTaskTemplates({ projectId })),

  // Project admins only. An empty body removes the type's template.
  setTaskTemplate: (projectId: string, taskType: string, body: string) =>
    flowResult<{ template?: ApiTaskTemplate }>(() =>
      taskV2.setTaskTemplate({ projectId, taskType, body })
    ),

  // Copies the task (fields, labels, milestone, subtasks) into its project and
  // links the copy to it. An empty title keeps the original's.
  duplicateTask: (id: string, title?: string) =>
    flowResult<{ task: ApiTask }>(() => taskV2.duplicateTask({ id, title: title || undefined })),

  // All rows are checked first; when `errors` is not empty nothing was created.
  importTasks: (projectId: string, rows: ApiImportTaskRow[]) =>
    flowResult<{ created?: number; taskIds?: string[]; errors?: ApiImportRowError[] }>(() =>
      taskV2.importTasks({ projectId, rows })
    ),

  // Typed relations replace the dependency endpoints: a dependency is a
  // "blocks" relation and is listed here as blocked_by.
  listTaskRelations: (taskId: string) =>
    oneKitResult(() => taskV2.listTaskRelations({ taskId })).map((response) =>
      toApiRelationGroups(response.groups)
    ),

  // direction is read from taskId's side: outward "blocks" means taskId
  // blocks otherTaskId, inward means taskId is blocked by it.
  addTaskRelation: (
    taskId: string,
    otherTaskId: string,
    type: ApiRelationType,
    direction: ApiRelationDirection
  ) =>
    flowResult<{ relationId: string; message: string }>(() =>
      taskV2.addTaskRelation({ taskId, body: { otherTaskId, type, direction } })
    ),

  removeTaskRelation: (taskId: string, relationId: string) =>
    flowResult<{ message: string }>(() => taskV2.removeTaskRelation({ taskId, relationId })),

  updateTaskStatus: (id: string, status: ApiTask['status']) =>
    flowResult<{ message: string }>(() => taskV2.updateTaskStatus({ id, body: { status } })),

  addComment: (data: { taskId: string; content: string }) =>
    flowResult<{ comment: ApiTaskComment }>(() =>
      taskV2.addComment({ taskId: data.taskId, content: data.content })
    ),

  deleteComment: (id: string) =>
    flowResult<{ message: string }>(() => taskV2.deleteComment({ id })),

  updateComment: (data: { id: string; content: string }) =>
    flowResult<{ comment: ApiTaskComment }>(() =>
      taskV2.updateComment({ id: data.id, content: data.content })
    ),

  // -- Task Activity ------------------------------------------------------

  getTaskActivity: (taskId: string) =>
    flowResult<{ activity: ApiTaskActivity[] }>(() => taskV2.getTaskActivity({ taskId })),

  getSubtasks: (id: string) =>
    flowResult<{ subtasks: ApiSubtask[] }>(() => taskV2.getSubtasks({ taskId: id })),

  // Backend returns { task_id, message } - not the created subtask itself.
  // Caller must refetch subtasks to see it appear.
  // A subtask inherits its parent's placement, so v2 asks only for the parent
  // and a title. v1 required project_id AND workspace_id, both @gt(0), and this
  // call site sent "0" for each: creating a subtask 400d on every attempt.
  createSubtask: (taskId: string, data: { title: string; assigneeId?: string }) =>
    flowResult<{ task_id: number; message: string }>(() =>
      taskV2.createSubtask({
        parentTaskId: String(Number(taskId)),
        title: data.title,
        assigneeId: data.assigneeId ? String(Number(data.assigneeId)) : undefined,
      })
    ),

  getAttachments: (id: string) =>
    flowResult<{ attachments: ApiAttachment[] }>(() => taskV2.getAttachments({ taskId: id })),

  addAttachment: (
    taskId: string,
    data: { name: string; size: number; mime?: string; url?: string }
  ) =>
    flowResult<{ attachment_id: number; message: string }>(() =>
      taskV2.createAttachment({
        taskId: String(taskId),
        name: data.name,
        size: String(Math.max(1, Math.round(data.size))),
        url: data.url ?? `attachment://${taskId}/${encodeURIComponent(data.name)}`,
      })
    ),

  removeAttachment: (taskId: string, attachmentId: string) =>
    flowResult<{ message: string }>(() => taskV2.deleteAttachment({ id: attachmentId })),

  // -- Time Logs ----------------------------------------------------------

  // durationMinutes is an int64, and OneKit puts an int64 on the wire as a
  // STRING. The interface above declares `number`, so TypeScript believed the
  // lie and `logs.reduce((sum, l) => sum + l.durationMinutes, 0)` concatenated
  // instead of adding: four entries of 2:00, 1:00, 2:15 and 1:30 rendered as
  // "20100226:30 of 40:00" and "50250566% of estimate", with the bar full and
  // an "Over estimate" badge (#1079).
  //
  // Coerced here rather than at the one call site that summed it, so the type
  // becomes true for every consumer instead of for one of them.
  getTimeLogs: (taskId: string) =>
    flowResult<{ timeLogs: ApiTimeLog[] }>(() => taskV2.getTimeLogs({ taskId })).map(
      (response) => ({
        timeLogs: (response.timeLogs ?? []).map((log) => ({
          ...log,
          actorName: log.actorName ?? '',
          actorInitials: log.actorInitials ?? '',
          durationMinutes: Number(log.durationMinutes),
        })),
      })
    ),

  logTime: (data: { task_id: number; duration_minutes: number; description?: string }) =>
    flowResult<{ time_log_id: number; message: string }>(() =>
      taskV2.createTimeLog({
        taskId: String(data.task_id),
        durationMinutes: String(data.duration_minutes),
        description: data.description ?? '-',
      })
    ),

  deleteTimeLog: (id: number) =>
    flowResult<{ message: string }>(() => taskV2.deleteTimeLog({ id: String(id) })),

  // -- Labels -------------------------------------------------------------

  // Labels are one business-wide pool now, so there is no workspace to scope
  // them by and no second "deprecated" variant to keep around.
  listLabels: () =>
    flowResult<{ labels: ApiLabel[] }>(() =>
      labelV2.listLabels({ page: 1, limit: 200, sortBy: '', sortDir: '' })
    ),

  createLabel: (data: { name: string; color: string }) =>
    flowResult<{ label: ApiLabel }>(() =>
      labelV2.createLabel({ name: data.name, color: data.color })
    ),

  updateLabel: (data: { id: number; name: string; color: string }) =>
    flowResult<{ message: string }>(() =>
      labelV2.updateLabel({ id: String(data.id), name: data.name, color: data.color })
    ),

  deleteLabel: (id: number) =>
    flowResult<{ message: string }>(() => labelV2.deleteLabel({ id: String(id) })),

  // task_id/label_ids stay numbers up through the hook and UI layer (TaskDetail
  // compares them against numeric ApiLabel.id values), so the string-on-the-wire
  // conversion happens only here, at the boundary - same int64-as-string
  // convention as createLabel above.
  setTaskLabels: (data: { task_id: number; label_ids: number[] }) =>
    flowResult(() =>
      labelV2.setTaskLabels({
        taskId: String(data.task_id),
        labelIds: data.label_ids.map((id) => String(id)),
      })
    ),

  // -- Statuses (F-A) -------------------------------------------------------

  // A project's statuses are its board columns, in sort order.
  listStatuses: (projectId: string) =>
    flowResult<{ statuses: ApiStatus[] }>(() =>
      statusClient
        .listStatuses({ projectId })
        .then((r) => ({ ...r, statuses: toApiStatuses(r.statuses) }))
    ),

  createStatus: (data: {
    projectId: string;
    name: string;
    bucket: string;
    legacyStatus?: string;
    color?: string;
    sortOrder?: number;
    isDefault?: boolean;
  }) =>
    flowResult<{ status: ApiStatus }>(() =>
      statusClient
        .createStatus({
          projectId: data.projectId,
          name: data.name,
          bucket: data.bucket,
          legacyStatus: data.legacyStatus,
          color: data.color,
          sortOrder: data.sortOrder,
          isDefault: data.isDefault,
        })
        .then((r) => ({ ...r, status: r.status ? toApiStatus(r.status) : undefined }))
    ),

  updateStatus: (data: {
    id: string;
    name: string;
    bucket: string;
    color: string;
    legacyStatus?: string;
    sortOrder?: number;
    isDefault?: boolean;
  }) =>
    flowResult<{ status: ApiStatus }>(() =>
      statusClient
        .updateStatus({
          id: data.id,
          body: {
            name: data.name,
            bucket: data.bucket,
            color: data.color,
            legacyStatus: data.legacyStatus,
            sortOrder: data.sortOrder,
            isDefault: data.isDefault,
          },
        })
        .then((r) => ({ ...r, status: r.status ? toApiStatus(r.status) : undefined }))
    ),

  // statusIds must be the project's whole set in the new order; anything else
  // is a 400 and nothing is written.
  reorderStatuses: (projectId: string, statusIds: string[]) =>
    flowResult<{ statuses: ApiStatus[] }>(() =>
      statusClient
        .reorderStatuses({ projectId, statusIds })
        .then((r) => ({ ...r, statuses: toApiStatuses(r.statuses) }))
    ),

  // A status that still has tasks needs moveToStatusId (409 otherwise), and a
  // project's last done status cannot be deleted (409).
  deleteStatus: (id: string, moveToStatusId?: string) =>
    flowResult<{ message: string; reassignedTaskCount: number }>(() =>
      statusClient.deleteStatus({ id, moveToStatusId })
    ),

  getStatusTemplate: () =>
    flowResult<{ statuses: ApiStatusTemplateItem[] }>(() =>
      statusClient.getStatusTemplate({}).then((r) => ({
        ...r,
        statuses: (r.statuses ?? []).map((item) => ({ ...item, sortOrder: item.sortOrder ?? 0 })),
      }))
    ),

  saveStatusTemplate: (statuses: ApiStatusTemplateItem[]) =>
    flowResult<{ statuses: ApiStatusTemplateItem[] }>(() =>
      statusClient.saveStatusTemplate({ statuses })
    ),

  // status_id 0 clears a task's custom status, putting it back on its
  // built-in string status - not a missing argument, so this always sends the
  // field rather than omitting it on falsy.
  setTaskStatus: (data: { taskId: string; statusId: string }) =>
    flowResult<{ message: string; status: string }>(() =>
      statusClient.setTaskStatus({ taskId: data.taskId, statusId: data.statusId })
    ),

  // -- Custom fields (flow.field.v2) -----------------------------------------

  // A project's fields in sort order, each with how many tasks hold a value.
  listFields: (projectId: string) =>
    flowResult<{ fields: ApiField[] }>(() =>
      fieldClient.listFields({ projectId }).then((r) => ({ fields: toApiFields(r.fields) }))
    ),

  // For a select, defaultValue may name an option by label: new options have
  // no id until the server assigns one.
  createField: (projectId: string, type: ApiFieldType, data: ApiFieldInput) =>
    flowResult<{ field: ApiField }>(() =>
      fieldClient
        .createField({ projectId, type, ...data })
        .then((r) => ({ field: r.field ? toApiField(r.field) : undefined }))
    ),

  // A replacement: send the whole field. An option sent with its id is kept,
  // so renaming it keeps every task value.
  updateField: (id: string, data: ApiFieldInput) =>
    flowResult<{ field: ApiField }>(() =>
      fieldClient
        .updateField({ id, body: data })
        .then((r) => ({ field: r.field ? toApiField(r.field) : undefined }))
    ),

  // fieldIds must be the project's whole list in the new order.
  reorderFields: (projectId: string, fieldIds: string[]) =>
    flowResult<{ fields: ApiField[] }>(() =>
      fieldClient
        .reorderFields({ projectId, fieldIds })
        .then((r) => ({ fields: toApiFields(r.fields) }))
    ),

  deleteField: (id: string) =>
    flowResult<{ clearedTaskCount: number }>(() =>
      fieldClient.deleteField({ id }).then((r) => ({ clearedTaskCount: r.clearedTaskCount ?? 0 }))
    ),

  // An entry with no value and no values clears that field.
  setTaskFieldValues: (taskId: string, values: ApiTaskFieldValueInput[]) =>
    flowResult<{ fieldValues: Record<string, ApiTaskFieldValue> }>(() =>
      taskV2
        .setTaskFieldValues({ taskId, values })
        .then((r) => ({ fieldValues: r.fieldValues ?? {} }))
    ),

  // -- Milestones ---------------------------------------------------------

  // v2 lists business-wide with project_id as an optional narrowing filter, so
  // the old string-or-object overload collapses to one optional project id.
  getMilestones: (projectId?: string) =>
    flowResult<{ milestones: ApiMilestone[] }>(() =>
      milestoneV2.listMilestones({
        projectId,
        page: 1,
        limit: 200,
        sortBy: '',
        sortDir: '',
      })
    ),

  // projectId is required rather than optional: v2 declares project_id
  // @required @gt(0), so every milestone belongs to a project and the caller
  // has to say which. The old signature let it be omitted and 400d.
  createMilestone: (data: Partial<ApiMilestone> & { projectId: string }) =>
    flowResult<{ milestone: ApiMilestone }>(() =>
      milestoneV2.createMilestone({
        projectId: data.projectId,
        name: data.name ?? '',
        description: data.description,
        targetDate: data.targetDate,
      })
    ),

  updateMilestone: (id: string, data: Partial<ApiMilestone>) =>
    flowResult<{ message: string }>(() =>
      milestoneV2.updateMilestone({ id, ...toMilestoneUpdatePayload(data) })
    ),

  deleteMilestone: (id: string) =>
    flowResult<Record<string, never>>(() => milestoneV2.deleteMilestone({ id })),

  // -- Cycles -------------------------------------------------------------

  // Cycles are project-scoped on v2: listCycles declares
  // project_id @required @gt(0), so unlike the other domains there is no
  // business-wide listing to fall back on and the caller must name a project.
  getCycles: (projectId: string) =>
    flowResult<{ cycles: ApiCycle[] }>(() =>
      cycleV2.listCycles({ projectId, page: 1, limit: 200, sortBy: '', sortDir: '' })
    ),

  createCycle: (data: Partial<ApiCycle> & { projectId: string }) =>
    flowResult<{ cycle: ApiCycle }>(() =>
      cycleV2.createCycle({
        projectId: data.projectId,
        name: data.name ?? '',
        startDate: data.startDate,
        endDate: data.endDate,
        goal: data.goal,
      })
    ),

  updateCycle: (id: string, data: Partial<ApiCycle>) =>
    flowResult<{ message: string }>(() =>
      cycleV2.updateCycle({ id, ...toCycleUpdatePayload(data) })
    ),

  getCycle: (id: string) => flowResult<{ cycle: ApiCycle }>(() => cycleV2.getCycle({ id })),

  // Project admins only. The cycle's tasks go back to the unplanned backlog.
  deleteCycle: (id: string) => flowResult<Record<string, never>>(() => cycleV2.deleteCycle({ id })),

  // Answers 409 when the project already has an active cycle.
  startCycle: (id: string, data: { lengthWeeks: number; goal?: string; startDate?: string }) =>
    flowResult<{ cycle: ApiCycle }>(() =>
      cycleV2.startCycle({
        id,
        lengthWeeks: data.lengthWeeks,
        goal: data.goal,
        startDate: data.startDate,
      })
    ),

  getUnfinishedCycleTasks: (id: string, page: number) =>
    flowResult<{ tasks?: ApiUnfinishedCycleTask[]; pagination?: ApiPagination }>(() =>
      cycleV2.listUnfinishedCycleTasks({ id, page, limit: 500 })
    ),

  // Answers 409 with code "cycle_tasks_undecided" when a task has no decision.
  completeCycle: (id: string, decisions: ApiCycleTaskDecision[]) =>
    flowResult<{ cycle: ApiCycle }>(() => cycleV2.completeCycle({ id, decisions })),

  // One write behind drag and drop on the Backlog: an empty cycleId is the
  // unplanned backlog; give at most one anchor.
  moveCycleTask: (data: {
    taskId: string;
    cycleId?: string;
    beforeTaskId?: string;
    afterTaskId?: string;
  }) =>
    flowResult<{ cycleId?: string; planRank?: string }>(() =>
      cycleV2.moveCycleTask({
        taskId: data.taskId,
        cycleId: data.cycleId || undefined,
        beforeTaskId: data.beforeTaskId,
        afterTaskId: data.afterTaskId,
      })
    ),

  getCycleCapacity: (id: string) =>
    flowResult<ApiCycleCapacity>(() => cycleV2.getCycleCapacity({ id })),

  // -- Views --------------------------------------------------------------

  // Saved views stay business-shared per the ledger, so there is no workspace
  // to scope the list by.
  getViews: () =>
    flowResult<{ views: ApiView[] }>(async () => {
      const res = await viewV2.listViews({ page: 1, limit: 200 });
      return { views: ((res as { views?: ApiView[] }).views ?? []).map(decodeApiView) };
    }),

  createView: (data: Partial<ApiView>) =>
    flowResult<{ view: ApiView }>(async () => {
      const res = (await viewV2.createView(
        toViewPayload(data) as Parameters<typeof viewV2.createView>[0]
      )) as { view?: ApiView };
      return { view: res.view ? decodeApiView(res.view) : res.view };
    }),

  updateView: (id: string, data: Partial<ApiView>) =>
    flowResult<{ message: string }>(() =>
      // Spelled out rather than spread behind a cast: the v2 request carries
      // `id` itself, so spreading a casted payload over an explicit `id`
      // silently overwrote it.
      viewV2.updateView({
        id,
        name: data.name,
        icon: data.icon,
        filters: data.filters !== undefined ? JSON.stringify(data.filters) : undefined,
        groupBy: data.groupBy,
        sortBy: data.sortBy,
        sortDir: data.sortDir,
        visibility: data.visibility,
      })
    ),

  deleteView: (id: string) => flowResult(() => viewV2.deleteView({ id })),

  // -- Insights -----------------------------------------------------------

  // Insights, team workload and the roadmap are all business-wide on v2 and
  // take no parameters at all.
  getInsights: () => flowResult<ApiInsights>(() => insightsV2.getInsights({})),

  // -- Team workload ------------------------------------------------------

  getTeamWorkload: () =>
    flowResult<{ members: ApiTeamWorkload[] }>(() => insightsV2.getTeamWorkload({})),

  // -- Roadmap ------------------------------------------------------------

  getRoadmap: () => flowResult<{ projects: ApiRoadmap[] }>(() => insightsV2.getRoadmap({})),

  // -- Notifications ------------------------------------------------------

  getNotifications: (params: { page?: number; limit?: number } = {}) =>
    flowResult<{ notifications: ApiNotification[]; pagination?: ApiPagination }>(() =>
      notificationClient.listNotifications(params)
    ),

  markNotificationRead: (id: string) =>
    flowResult(() => notificationClient.markNotificationRead({ id })),

  markAllNotificationsRead: () => flowResult(() => notificationClient.markAllNotificationsRead({})),

  // -- User Settings ------------------------------------------------------

  getUserSettings: () => flowResult<ApiUserSettings>(() => settingClient.getUserSettings({})),

  updateUserSettings: (data: ApiUserSettings) =>
    flowResult(() => settingClient.updateUserSettings(toUserSettingsPayload(data))),

  // -- Account / Profile --------------------------------------------------

  updateProfile: (data: { name?: string; email?: string }) =>
    flowResult(() =>
      userClient.updateProfile({
        name: data.name ?? '',
        email: data.email,
      })
    ),

  changePassword: (data: { currentPassword: string; newPassword: string }) =>
    flowResult(() =>
      userClient.changePassword({
        currentPassword: data.currentPassword,
        newPassword: data.newPassword,
      })
    ),
};
