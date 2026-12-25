import {
  encodeGetCycleCapacityResponse,
  encodeGetCycleResponse,
  encodeListCyclesResponse,
  encodeListUnfinishedCycleTasksResponse,
  type Cycle,
} from '@voxire/voxie/flow/cycle/v2/types';
import { encodeListFieldsResponse, type Field } from '@voxire/voxie/flow/field/v2/types';
import { encodeListLabelsResponse, type Label } from '@voxire/voxie/flow/label/v2/types';
import {
  encodeListMilestonesResponse,
  type Milestone,
} from '@voxire/voxie/flow/milestone/v2/types';
import {
  encodeListNotificationsResponse,
  type Notification,
} from '@voxire/voxie/flow/notification/v1/types';
import {
  encodeGetProjectLabourCostResponse,
  encodeGetProjectResponse,
  encodeGetProjectViewSettingsResponse,
  encodeListArchivedProjectsResponse,
  encodeListProjectMembersResponse,
  encodeListProjectsResponse,
  type Project,
  type ProjectMember,
} from '@voxire/voxie/flow/project/v2/types';
import { encodeGetUserSettingsResponse } from '@voxire/voxie/flow/setting/v1/types';
import { encodeListStatusesResponse, type Status } from '@voxire/voxie/flow/status/v2/types';
import {
  encodeGetAttachmentsResponse,
  encodeGetMyTasksProjectResponse,
  encodeGetMyTasksResponse,
  encodeGetSubtasksResponse,
  encodeGetTaskActivityResponse,
  encodeGetTaskDetailResponse,
  encodeGetTimeLogsResponse,
  encodeListEpicRollupsResponse,
  encodeListMentionGroupsResponse,
  encodeListTaskLinksResponse,
  encodeListTaskRelationsResponse,
  encodeListTaskTemplatesResponse,
  encodeListTasksResponse,
  encodeTaskFollowResponse,
  type Attachment,
  type FlowTask,
  type TaskActivity,
  type TaskComment,
  type TimeLog,
} from '@voxire/voxie/flow/task/v2/types';
import {
  encodeGetWorkDayResponse,
  encodeListTeamWorkDaysResponse,
  encodeListWorkDaysResponse,
  type WorkDay,
  type WorkDayLine,
} from '@voxire/voxie/flow/time/v2/types';
import { encodeListViewsResponse, type View } from '@voxire/voxie/flow/view/v2/types';
import { encodeListEmployeesResponse } from '@voxire/voxie/hr/employee/v1/types';
import { encodeListLeaveRequestsResponse } from '@voxire/voxie/hr/leave/v1/types';
import { encodeListWorkSchedulesResponse } from '@voxire/voxie/hr/work_schedule/v1/types';
import {
  encodeListNotificationLevelsResponse,
  encodeListNotificationsResponse as encodeListHubNotificationsResponse,
  type NotificationLevel,
} from '@voxire/voxie/hub/notification/v1/types';
import { encodeGetMySubscriptionResponse } from '@voxire/voxie/hub/subscription/v1/types';
import { encodeListTeamResponse } from '@voxire/voxie/hub/team/members/v1/types';
import { encodeGetProjectDashboardResponse } from '@voxire/voxie/insights/dashboard/v1/types';
import { encodeGetInsightsSettingsResponse } from '@voxire/voxie/insights/setting/v1/types';
import type { BrowserContext, Page, Route } from '../../fixtures';
import { ALL_APP_IDS, PORTAL_URL, stubMobileSession, type MobileLanguage } from './session';

export const FLOW_URL = `${PORTAL_URL}/flow`;

/** The signed in owner, as `stubMobileSession` names them. */
export const FLOW_ME = { id: '1', name: 'Sam Test', email: 'sam@example.test' };
export const FLOW_PROJECT_ID = '1';
export const FLOW_SECOND_PROJECT_ID = '2';
/** The default tasks of the default project: 101 to 112 live, 113 and 114 archived. */
export const FLOW_TASK_IDS = Array.from({ length: 12 }, (_, index) => String(101 + index));
export const FLOW_ARCHIVED_TASK_IDS = ['113', '114'];
/** The task that comes with comments, subtasks, an attachment and logged time. */
export const FLOW_DETAIL_TASK_ID = '101';
export const FLOW_ACTIVE_CYCLE_ID = '50';
export const FLOW_UPCOMING_CYCLE_ID = '51';
export const FLOW_MILESTONE_ID = '70';
export const FLOW_VIEW_IDS = ['80', '81'];
/** A Wednesday morning: outside quiet hours, and the same calendar day in UTC and Beirut. */
export const FLOW_NOW = '2026-03-11T10:00:00Z';

/** `YYYY-MM-DD`, `offset` days from the stubbed today. */
export function flowDay(offset = 0, now: string | Date = FLOW_NOW): string {
  const day = new Date(now);
  day.setUTCDate(day.getUTCDate() + offset);
  return day.toISOString().slice(0, 10);
}

const TEXT = {
  en: {
    project: 'Store opening',
    projectDescription: 'Everything needed to open the Hamra branch on time.',
    secondProject: 'Website refresh',
    secondProjectDescription: 'New menu pages and online ordering.',
    people: ['Layla Haddad', 'Omar Khoury', 'Maya Nassar'],
    labels: ['Supplier', 'Urgent fix', 'Paperwork'],
    cycles: ['Opening week', 'Second week'],
    cycleGoal: 'Pass the inspection and open the doors.',
    milestone: 'Soft opening',
    milestoneDescription: 'Friends and family evening before the public opening.',
    views: ['Due in the next 7 days', 'High priority'],
    tasks: [
      'Sign the lease addendum',
      'Order the espresso machine and the two grinders from the supplier in Milan, and confirm the delivery window with the landlord before the kitchen fit-out starts',
      'Book the health inspection',
      'Train the opening team on the till',
      'Print the menus',
      'Agree the opening week rota with every shift lead and send it to payroll',
      'Install the card terminals',
      'Stock the dry store',
      'Photograph the new dishes for the website and the delivery apps',
      'Fix the leaking sink in the back kitchen',
      'Hang the sign',
      'Send the opening invitation',
      'Old supplier comparison',
      'Draft floor plan, first version',
    ],
    taskDescription:
      'The landlord sent the addendum on Monday. Legal needs two working days to review it before we sign.',
    subtasks: ['Read the addendum', 'Send it to legal'],
    comments: [
      'Legal has the draft. They asked for the original lease too.',
      'Sent. The landlord wants it signed before the weekend.',
      'I can drop the signed copy at their office on Thursday morning.',
    ],
    attachment: 'lease-addendum.pdf',
    timeLog: 'Call with the landlord',
    lines: ['Supplier calls', 'Lease review', 'Team training'],
    notifications: [
      ['Layla assigned you a task', 'Sign the lease addendum'],
      ['Omar mentioned you', 'Can you confirm the delivery window?'],
      ['Maya commented', 'The inspector can come on Tuesday.'],
    ],
    schedule: 'Standard week',
  },
  ar: {
    project: 'افتتاح الفرع',
    projectDescription: 'كل ما نحتاجه لافتتاح فرع الحمرا في موعده.',
    secondProject: 'تحديث الموقع',
    secondProjectDescription: 'صفحات القائمة الجديدة والطلب عبر الإنترنت.',
    people: ['ليلى حداد', 'عمر خوري', 'مايا نصار'],
    labels: ['المورّد', 'إصلاح عاجل', 'أوراق'],
    cycles: ['أسبوع الافتتاح', 'الأسبوع الثاني'],
    cycleGoal: 'اجتياز التفتيش وفتح الأبواب.',
    milestone: 'الافتتاح التجريبي',
    milestoneDescription: 'أمسية للأهل والأصدقاء قبل الافتتاح العام.',
    views: ['مستحقة خلال 7 أيام', 'أولوية عالية'],
    tasks: [
      'توقيع ملحق عقد الإيجار',
      'طلب ماكينة الإسبريسو والمطحنتين من المورّد في ميلانو، وتأكيد موعد التسليم مع المالك قبل بدء تجهيز المطبخ',
      'حجز موعد التفتيش الصحي',
      'تدريب فريق الافتتاح على نقطة البيع',
      'طباعة قوائم الطعام',
      'الاتفاق على جدول مناوبات أسبوع الافتتاح مع كل مسؤول مناوبة وإرساله إلى الرواتب',
      'تركيب أجهزة الدفع بالبطاقة',
      'تعبئة المخزن الجاف',
      'تصوير الأطباق الجديدة للموقع وتطبيقات التوصيل',
      'إصلاح تسريب المغسلة في المطبخ الخلفي',
      'تعليق اللافتة',
      'إرسال دعوة الافتتاح',
      'مقارنة المورّدين القديمة',
      'مسودة مخطط الصالة، النسخة الأولى',
    ],
    taskDescription:
      'أرسل المالك الملحق يوم الاثنين. يحتاج القسم القانوني إلى يومي عمل لمراجعته قبل التوقيع.',
    subtasks: ['قراءة الملحق', 'إرساله إلى القسم القانوني'],
    comments: [
      'المسودة عند القسم القانوني. طلبوا العقد الأصلي أيضاً.',
      'تم الإرسال. المالك يريد التوقيع قبل نهاية الأسبوع.',
      'أستطيع إيصال النسخة الموقّعة إلى مكتبهم صباح الخميس.',
    ],
    attachment: 'lease-addendum.pdf',
    timeLog: 'مكالمة مع المالك',
    lines: ['مكالمات المورّدين', 'مراجعة العقد', 'تدريب الفريق'],
    notifications: [
      ['أسندت ليلى مهمة إليك', 'توقيع ملحق عقد الإيجار'],
      ['ذكرك عمر', 'هل تؤكد موعد التسليم؟'],
      ['علّقت مايا', 'يستطيع المفتش الحضور يوم الثلاثاء.'],
    ],
    schedule: 'الأسبوع الاعتيادي',
  },
} as const;

const initials = (name: string): string =>
  name
    .split(' ')
    .map((part) => part[0])
    .join('')
    .slice(0, 2)
    .toUpperCase();

export function flowProject(overrides: Project = {}): Project {
  return {
    id: FLOW_PROJECT_ID,
    ownerId: '1',
    name: TEXT.en.project,
    description: TEXT.en.projectDescription,
    icon: 'folder',
    color: '#64C5B9',
    status: 'active',
    visibility: 'private',
    isPersonal: false,
    developerMode: false,
    code: 'OPS',
    createdBy: FLOW_ME.id,
    createdAt: `${flowDay(-30)}T08:00:00Z`,
    updatedAt: `${flowDay(-1)}T08:00:00Z`,
    taskCount: 12,
    completedCount: 2,
    memberCount: 4,
    ...overrides,
  };
}

export function flowStatus(overrides: Status = {}): Status {
  return {
    id: '1',
    projectId: FLOW_PROJECT_ID,
    name: 'To Do',
    bucket: 'backlog',
    legacyStatus: 'todo',
    color: '#9ca3af',
    sortOrder: 0,
    isDefault: false,
    ...overrides,
  };
}

/** The five columns of a project board, ids 1 to 5 in board order. */
export function flowStatuses(projectId: string = FLOW_PROJECT_ID): Status[] {
  const rows: [string, string, string, string][] = [
    ['Backlog', 'backlog', 'backlog', '#94a3b8'],
    ['To Do', 'backlog', 'todo', '#9ca3af'],
    ['In Progress', 'active', 'in_progress', '#3b82f6'],
    ['In Review', 'active', 'in_review', '#f59e0b'],
    ['Done', 'done', 'done', '#22c55e'],
  ];
  return rows.map(([name, bucket, legacyStatus, color], index) =>
    flowStatus({
      id: String(index + 1),
      projectId,
      name,
      bucket,
      legacyStatus,
      color,
      sortOrder: index * 10,
      isDefault: legacyStatus === 'todo',
    })
  );
}

export function flowMember(overrides: ProjectMember = {}): ProjectMember {
  return {
    id: '1',
    projectId: FLOW_PROJECT_ID,
    userId: FLOW_ME.id,
    name: FLOW_ME.name,
    email: FLOW_ME.email,
    role: 'admin',
    addedBy: FLOW_ME.id,
    addedAt: `${flowDay(-30)}T08:00:00Z`,
    ...overrides,
  };
}

/** The owner plus three teammates, user ids 1 to 4. */
export function flowMembers(language: MobileLanguage = 'en'): ProjectMember[] {
  return [
    flowMember(),
    ...TEXT[language].people.map((name, index) =>
      flowMember({
        id: String(index + 2),
        userId: String(index + 2),
        name,
        email: `${TEXT.en.people[index].split(' ')[0].toLowerCase()}@example.test`,
        role: 'member',
      })
    ),
  ];
}

export function flowLabel(overrides: Label = {}): Label {
  return { id: '1', name: TEXT.en.labels[0], color: '#3b82f6', ...overrides };
}

export function flowLabels(language: MobileLanguage = 'en'): Label[] {
  const colors = ['#3b82f6', '#ef4444', '#a855f7'];
  return TEXT[language].labels.map((name, index) =>
    flowLabel({ id: String(index + 1), name, color: colors[index] })
  );
}

/**
 * A task as the API sends it. `status` is the built-in status and `statusId`
 * the board column, so override both together, and `labels` holds label ids.
 */
export function flowTask(overrides: FlowTask = {}): FlowTask {
  const id = overrides.id ?? FLOW_TASK_IDS[0];
  return {
    id,
    projectId: FLOW_PROJECT_ID,
    ownerId: '1',
    title: TEXT.en.tasks[0],
    description: '',
    status: 'todo',
    statusId: '2',
    statusName: 'To Do',
    statusColor: '#9ca3af',
    priority: 'medium',
    reporterId: FLOW_ME.id,
    sortOrder: id,
    labels: [],
    createdAt: `${flowDay(-14)}T09:00:00Z`,
    updatedAt: `${flowDay(-1)}T09:00:00Z`,
    identifier: `OPS-${Number(id) - 100}`,
    projectName: TEXT.en.project,
    projectColor: '#64C5B9',
    subtaskCount: 0,
    completedSubtasks: 0,
    commentCount: 0,
    attachmentCount: 0,
    archived: false,
    ...overrides,
  };
}

/** Twelve live tasks across the five columns, then two archived ones. */
export function flowTasks(language: MobileLanguage = 'en'): FlowTask[] {
  const text = TEXT[language];
  const statuses = flowStatuses();
  const people = flowMembers(language);
  // [column, priority, assignee (0 is nobody), due in days, label ids, cycle, milestone]
  const rows: [number, string, number, number | null, string[], boolean, boolean][] = [
    [3, 'urgent', 1, 1, ['3'], true, true],
    [3, 'high', 2, 3, ['1'], true, false],
    [2, 'high', 3, -2, ['3'], true, true],
    [2, 'medium', 4, 5, [], true, false],
    [2, 'low', 1, 9, [], false, false],
    [4, 'medium', 2, 0, ['3'], true, false],
    [4, 'high', 3, 2, ['1', '2'], true, false],
    [1, 'none', 0, null, [], false, false],
    [1, 'low', 0, null, [], false, false],
    [3, 'urgent', 1, -1, ['2'], true, false],
    [5, 'medium', 4, -3, [], true, true],
    [5, 'low', 1, -5, [], false, false],
    [5, 'low', 2, -20, ['1'], false, false],
    [1, 'none', 0, null, [], false, false],
  ];
  return rows.map(([column, priority, person, due, labels, inCycle, inMilestone], index) => {
    const status = statuses[column - 1];
    const assignee = person ? people[person - 1] : undefined;
    const done = status.bucket === 'done';
    return flowTask({
      id: String(101 + index),
      title: text.tasks[index],
      description: index === 0 ? text.taskDescription : '',
      status: status.legacyStatus,
      statusId: status.id,
      statusName: status.name,
      statusColor: status.color,
      priority,
      assigneeId: assignee?.userId,
      assigneeName: assignee?.name,
      assigneeInitials: assignee?.name ? initials(assignee.name) : undefined,
      dueDate: due === null ? undefined : flowDay(due),
      startDate: due === null ? undefined : flowDay(due - 4),
      completedAt: done ? `${flowDay(-1)}T15:00:00Z` : undefined,
      labels,
      projectName: text.project,
      cycleId: inCycle ? FLOW_ACTIVE_CYCLE_ID : undefined,
      cycleName: inCycle ? text.cycles[0] : undefined,
      milestoneId: inMilestone ? FLOW_MILESTONE_ID : undefined,
      storyPoints: column > 1 ? (index % 3) + 1 : undefined,
      estimatedHours: column > 1 ? (index % 4) + 1 : undefined,
      subtaskCount: index === 0 ? 2 : 0,
      completedSubtasks: index === 0 ? 1 : 0,
      commentCount: index === 0 ? 3 : 0,
      attachmentCount: index === 0 ? 1 : 0,
      archived: index >= 12,
    });
  });
}

export function flowCycle(overrides: Cycle = {}): Cycle {
  return {
    id: FLOW_ACTIVE_CYCLE_ID,
    projectId: FLOW_PROJECT_ID,
    name: TEXT.en.cycles[0],
    startDate: flowDay(-2),
    endDate: flowDay(11),
    status: 'active',
    scope: 8,
    completed: 1,
    goal: TEXT.en.cycleGoal,
    startedAt: `${flowDay(-2)}T08:00:00Z`,
    totals: { backlog: 2, active: 5, done: 1, cancelled: 0 },
    estimateMinutes: 1200,
    committedPoints: 14,
    completedPoints: 2,
    scopeAddedPoints: 0,
    scopeAddedCount: 0,
    carriedOver: [],
    ...overrides,
  };
}

/** One running cycle that holds eight of the default tasks, and one upcoming. */
export function flowCycles(language: MobileLanguage = 'en'): Cycle[] {
  const [first, second] = TEXT[language].cycles;
  return [
    flowCycle({ name: first, goal: TEXT[language].cycleGoal }),
    flowCycle({
      id: FLOW_UPCOMING_CYCLE_ID,
      name: second,
      goal: '',
      startDate: flowDay(12),
      endDate: flowDay(25),
      status: 'upcoming',
      scope: 0,
      completed: 0,
      startedAt: undefined,
      totals: { backlog: 0, active: 0, done: 0, cancelled: 0 },
      estimateMinutes: 0,
      committedPoints: 0,
      completedPoints: 0,
    }),
  ];
}

export function flowMilestone(overrides: Milestone = {}): Milestone {
  return {
    id: FLOW_MILESTONE_ID,
    projectId: FLOW_PROJECT_ID,
    name: TEXT.en.milestone,
    targetDate: flowDay(6),
    progress: 33,
    computedProgress: 33,
    doneCount: 1,
    taskCount: 3,
    overdueCount: 1,
    status: 'active',
    description: TEXT.en.milestoneDescription,
    project: { name: TEXT.en.project, color: '#64C5B9' },
    ...overrides,
  };
}

/** A saved view. `filters` is the JSON string the API stores. */
export function flowView(overrides: View = {}): View {
  return {
    id: FLOW_VIEW_IDS[0],
    name: TEXT.en.views[0],
    icon: 'filter',
    filters: JSON.stringify({ due: ['next_7'] }),
    groupBy: 'status',
    sortBy: 'due_date',
    sortDir: 'asc',
    visibility: 'private',
    ...overrides,
  };
}

export function flowNotification(overrides: Notification = {}): Notification {
  return {
    id: '900',
    type: 'assigned',
    title: TEXT.en.notifications[0][0],
    description: TEXT.en.notifications[0][1],
    taskId: FLOW_DETAIL_TASK_ID,
    taskTitle: TEXT.en.tasks[0],
    actorId: '2',
    actorName: TEXT.en.people[0],
    actorInitials: initials(TEXT.en.people[0]),
    project: TEXT.en.project,
    projectColor: '#64C5B9',
    read: false,
    timestamp: `${flowDay(0)}T08:30:00Z`,
    ...overrides,
  };
}

export type FlowWorkDay = WorkDay & { lines?: WorkDayLine[] };

/** One person's day of logged hours. `lines` are the entries My day lists. */
export function flowWorkDay(overrides: FlowWorkDay = {}): FlowWorkDay {
  const userId = overrides.userId ?? FLOW_ME.id;
  const date = overrides.date ?? flowDay(0);
  const id = overrides.id ?? `${userId}${date.replace(/-/g, '')}`;
  return {
    id,
    employeeId: `20${userId}`,
    userId,
    date,
    timezone: 'Asia/Beirut',
    workMode: 'onsite',
    startTime: '09:00',
    endTime: '17:30',
    breakMinutes: 30,
    status: 'draft',
    clockedMinutes: 480,
    loggedMinutes: 420,
    gapMinutes: 60,
    loggedBy: userId,
    createdAt: `${date}T06:00:00Z`,
    updatedAt: `${date}T14:30:00Z`,
    ...overrides,
  };
}

export function flowWorkDayLine(overrides: WorkDayLine = {}): WorkDayLine {
  return {
    id: '1',
    projectId: FLOW_PROJECT_ID,
    taskId: FLOW_DETAIL_TASK_ID,
    workMode: 'onsite',
    description: TEXT.en.lines[0],
    durationMinutes: 120,
    isBillable: false,
    status: 'draft',
    loggedBy: FLOW_ME.id,
    ...overrides,
  };
}

/** Monday to today for all four people, with entries on the owner's days. */
export function flowWorkDays(language: MobileLanguage = 'en'): FlowWorkDay[] {
  const text = TEXT[language];
  const minutes = [180, 150, 90];
  return [-2, -1, 0].flatMap((offset) =>
    flowMembers(language).map((member, person) => {
      const day = flowWorkDay({
        userId: member.userId,
        date: flowDay(offset),
        clockedMinutes: 480 - person * 30,
        loggedMinutes: 420 - person * 45,
        gapMinutes: 60 + person * 15,
      });
      if (member.userId !== FLOW_ME.id) return day;
      return {
        ...day,
        lines: text.lines.map((description, index) =>
          flowWorkDayLine({
            id: `${day.id}${index}`,
            workDayId: day.id,
            taskId: FLOW_TASK_IDS[index],
            description,
            durationMinutes: minutes[index],
            createdAt: `${day.date}T1${index}:00:00Z`,
            updatedAt: `${day.date}T1${index}:00:00Z`,
          })
        ),
      };
    })
  );
}

/** What the task page and the task drawer read on top of the task itself. */
export interface FlowTaskDetail {
  subtasks?: FlowTask[];
  comments?: TaskComment[];
  activity?: TaskActivity[];
  attachments?: Attachment[];
  timeLogs?: TimeLog[];
  following?: boolean;
  followers?: number;
}

/** Subtasks, three comments, activity, one attachment and one time log. */
export function flowTaskDetail(
  language: MobileLanguage = 'en',
  taskId: string = FLOW_DETAIL_TASK_ID
): FlowTaskDetail {
  const text = TEXT[language];
  const people = flowMembers(language);
  const author = (index: number) => {
    const person = people[index % people.length];
    return {
      userId: person.userId,
      actorName: person.name,
      actorInitials: initials(person.name ?? ''),
    };
  };
  return {
    subtasks: text.subtasks.map((title, index) =>
      flowTask({
        id: String(201 + index),
        parentTaskId: taskId,
        title,
        status: index === 0 ? 'done' : 'todo',
        statusId: index === 0 ? '5' : '2',
        statusName: index === 0 ? 'Done' : 'To Do',
        projectName: text.project,
      })
    ),
    comments: text.comments.map((content, index) => ({
      id: String(301 + index),
      taskId,
      ...author(index + 1),
      content,
      isEdited: false,
      createdAt: `${flowDay(-2 + index)}T0${7 + index}:15:00Z`,
      updatedAt: `${flowDay(-2 + index)}T0${7 + index}:15:00Z`,
    })),
    activity: [
      {
        id: '401',
        taskId,
        ...author(1),
        action: 'status_changed',
        oldValue: 'todo',
        newValue: 'in_progress',
        createdAt: `${flowDay(-3)}T09:00:00Z`,
      },
      {
        id: '402',
        taskId,
        ...author(0),
        action: 'priority_changed',
        oldValue: 'high',
        newValue: 'urgent',
        createdAt: `${flowDay(-2)}T06:30:00Z`,
      },
    ],
    attachments: [
      {
        id: '501',
        taskId,
        name: text.attachment,
        url: '',
        size: '184320',
        uploadedBy: FLOW_ME.id,
        createdAt: `${flowDay(-2)}T07:00:00Z`,
      },
    ],
    timeLogs: [
      {
        id: '601',
        taskId,
        ...author(0),
        durationMinutes: '45',
        description: text.timeLog,
        loggedAt: `${flowDay(-1)}T10:00:00Z`,
        createdAt: `${flowDay(-1)}T10:00:00Z`,
      },
    ],
    following: true,
    followers: 2,
  };
}

export interface FlowWorkspaceOptions {
  language?: MobileLanguage;
  /** Passed to `stubMobileSession`. The owner with every app by default. */
  session?: Omit<NonNullable<Parameters<typeof stubMobileSession>[2]>, 'language'>;
  /** The page's clock starts here and keeps running. `null` leaves the real clock. */
  now?: string | Date | null;
  projects?: Project[];
  archivedProjects?: Project[];
  /** Columns per project. The default gives every project the same five. */
  statuses?: Status[];
  /** Live and archived tasks of every project together. */
  tasks?: FlowTask[];
  members?: ProjectMember[];
  labels?: Label[];
  cycles?: Cycle[];
  milestones?: Milestone[];
  fields?: Field[];
  views?: View[];
  notifications?: Notification[];
  /** The bell menu level per project. Empty means every project uses the normal settings. */
  notificationLevels?: NotificationLevel[];
  workDays?: FlowWorkDay[];
  /** Keyed by task id. A task without an entry has an empty thread. */
  taskDetails?: Record<string, FlowTaskDetail>;
}

/** The datasets the stubs answer with, after defaults: read ids and titles from here. */
export interface FlowWorkspace {
  language: MobileLanguage;
  projects: Project[];
  archivedProjects: Project[];
  statuses: Status[];
  tasks: FlowTask[];
  members: ProjectMember[];
  labels: Label[];
  cycles: Cycle[];
  milestones: Milestone[];
  fields: Field[];
  views: View[];
  notifications: Notification[];
  notificationLevels: NotificationLevel[];
  workDays: FlowWorkDay[];
  taskDetails: Record<string, FlowTaskDetail>;
}

const API = 'localhost:9999';
const HUB_EVENT: Record<string, string> = {
  assigned: 'flow.task.assigned',
  mention: 'flow.task.mentioned',
  comment: 'flow.task.commented',
  status_change: 'flow.task.status_changed',
  due_soon: 'flow.task.due_soon',
};
const escapeForPattern = (path: string): string => path.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Matches one API path exactly, with any query. `:id` stands for a numeric id. */
const api = (path: string): RegExp =>
  new RegExp(`${API}${escapeForPattern(path).replace(/:id/g, '(\\d+)')}(\\?.*)?$`);

const page1 = (total: number) => ({
  page: 1,
  limit: 500,
  total,
  totalPages: 1,
  hasNext: false,
  hasPrev: false,
});

function resolve(options: FlowWorkspaceOptions): FlowWorkspace {
  const language = options.language ?? 'en';
  const text = TEXT[language];
  const projects = options.projects ?? [
    flowProject({ name: text.project, description: text.projectDescription }),
    flowProject({
      id: FLOW_SECOND_PROJECT_ID,
      name: text.secondProject,
      description: text.secondProjectDescription,
      color: '#f59e0b',
      visibility: 'public',
      code: 'WEB',
      taskCount: 0,
      completedCount: 0,
      memberCount: 2,
    }),
  ];
  return {
    language,
    projects,
    archivedProjects: options.archivedProjects ?? [],
    statuses:
      options.statuses ??
      projects.flatMap((project) => flowStatuses(project.id ?? FLOW_PROJECT_ID)),
    tasks: options.tasks ?? flowTasks(language),
    members: options.members ?? flowMembers(language),
    labels: options.labels ?? flowLabels(language),
    cycles: options.cycles ?? flowCycles(language),
    milestones: options.milestones ?? [
      flowMilestone({
        name: text.milestone,
        description: text.milestoneDescription,
        project: { name: text.project, color: '#64C5B9' },
      }),
    ],
    fields: options.fields ?? [],
    views: options.views ?? [
      flowView({ name: text.views[0] }),
      flowView({
        id: FLOW_VIEW_IDS[1],
        name: text.views[1],
        filters: JSON.stringify({ priority: ['urgent', 'high'] }),
      }),
    ],
    notifications:
      options.notifications ??
      text.notifications.map(([title, description], index) =>
        flowNotification({
          id: String(900 + index),
          type: ['assigned', 'mention', 'comment'][index],
          title,
          description,
          taskTitle: text.tasks[0],
          actorId: String(index + 2),
          actorName: text.people[index],
          actorInitials: initials(text.people[index]),
          project: text.project,
          read: index === 2,
          timestamp: `${flowDay(-index)}T08:30:00Z`,
        })
      ),
    notificationLevels: options.notificationLevels ?? [],
    workDays: options.workDays ?? flowWorkDays(language),
    taskDetails: options.taskDetails ?? { [FLOW_DETAIL_TASK_ID]: flowTaskDetail(language) },
  };
}

function refuseWrite(route: Route): Promise<void> {
  const request = route.request();
  if (['GET', 'OPTIONS'].includes(request.method())) return route.fallback();
  return route.fulfill({
    status: 500,
    json: { error: 'TEST_LEAK', message: `Unstubbed inbox write: ${request.url()}` },
  });
}

/**
 * Signs in through `stubMobileSession` and answers every read the Flow layout
 * and its screens make, from one consistent dataset. Call before `page.goto`.
 * Only reads are answered, so a write nobody stubbed still fails as a
 * TEST_LEAK. A later `page.route` for the same URL wins over these.
 */
export async function stubFlowWorkspace(
  page: Page,
  context: BrowserContext,
  options: FlowWorkspaceOptions = {}
): Promise<FlowWorkspace> {
  const data = resolve(options);
  const { language } = data;
  await stubMobileSession(page, context, { ...options.session, language });
  if (options.now !== null) await page.clock.install({ time: options.now ?? FLOW_NOW });

  const read = async (
    path: string,
    answer: (url: URL, ids: string[]) => Record<string, unknown> | null
  ): Promise<void> => {
    const pattern = api(path);
    await page.route(pattern, (route: Route) => {
      if (route.request().method() !== 'GET') return route.fallback();
      const url = new URL(route.request().url());
      const json = answer(url, (pattern.exec(route.request().url()) ?? []).slice(1, -1));
      return json
        ? route.fulfill({ json })
        : route.fulfill({ status: 404, json: { error: 'not_found' } });
    });
  };
  const inProject = <T extends { projectId?: string }>(rows: T[], url: URL): T[] => {
    const projectId = url.searchParams.get('project_id');
    return projectId ? rows.filter((row) => row.projectId === projectId) : rows;
  };
  const inRange = (url: URL): FlowWorkDay[] => {
    const from = url.searchParams.get('from') ?? '';
    const to = url.searchParams.get('to') ?? '9999';
    return data.workDays.filter((day) => (day.date ?? '') >= from && (day.date ?? '') <= to);
  };
  const withoutLines = (days: FlowWorkDay[]): WorkDay[] =>
    days.map(({ lines: _lines, ...day }) => day);
  const detail = (taskId: string): FlowTaskDetail => data.taskDetails[taskId] ?? {};

  // Shell and people.
  await read('/hub/subscription/v1/my', () =>
    encodeGetMySubscriptionResponse({
      subscription: {
        id: '1',
        planName: 'Business',
        planSlug: 'business',
        apps: options.session?.appIds ?? ALL_APP_IDS,
        status: 'active',
        seatCount: data.members.length,
      },
    })
  );
  await read('/hub/team/members/v1/members', () =>
    encodeListTeamResponse({
      users: data.members.map((member) => ({
        id: member.userId,
        email: member.email,
        fullName: member.name,
        isActive: true,
        memberType: member.userId === FLOW_ME.id ? 'owner' : 'member',
        licensedAppIds: ['flow'],
        effectiveAccess: {
          businessId: '1',
          dashPermissions: [],
          subscribedApps: ['flow'],
          licenses: [],
          apps: [
            {
              appId: 'flow',
              licensed: true,
              hasAccess: true,
              permissions: [],
              permissionScopes: [],
              sources: ['explicit'],
            },
          ],
          isOwner: member.userId === FLOW_ME.id,
          isAdmin: false,
          authorizationVersion: '1',
        },
      })),
      total: data.members.length,
    })
  );
  // The shared session stub answers any method under this path with 200, so
  // inbox writes are refused here to keep them a TEST_LEAK until stubbed.
  await page.route('**/hub/notification/v1/notifications**', refuseWrite);
  await page.route('**/hub/notification/v1/notifications/**', refuseWrite);
  // The shell bell and the Flow inbox both read the hub list.
  await read('/hub/notification/v1/notifications', () =>
    encodeListHubNotificationsResponse({
      notifications: data.notifications.map((notification) => ({
        id: notification.id,
        title: notification.title,
        body: notification.description,
        app: 'flow',
        read: notification.read,
        createdAt: notification.timestamp,
        eventType: HUB_EVENT[notification.type ?? ''] ?? 'flow.task.assigned',
        actorId: notification.actorId,
        actorName: notification.actorName,
        subjectType: 'task',
        subjectId: notification.taskId,
        subjectTitle: notification.taskTitle,
        contextLabel: notification.project,
        contextColor: notification.projectColor,
        needsAction: !notification.read,
        done: false,
      })),
      nextCursor: '',
      needsYouCount: data.notifications.filter((notification) => !notification.read).length,
    })
  );
  await read('/hub/notification/v1/levels', () =>
    encodeListNotificationLevelsResponse({ levels: data.notificationLevels })
  );
  await read('/hr/employee/v1/employees', () =>
    encodeListEmployeesResponse({
      employees: data.members.map((member) => ({
        id: `20${member.userId}`,
        ownerId: '1',
        userId: member.userId,
        status: 'active',
        contractType: 'full_time',
        workScheduleId: '1',
      })),
      total: data.members.length,
      limit: 500,
      offset: 0,
    })
  );
  await read('/hr/work-schedule/v1/work-schedules', () =>
    encodeListWorkSchedulesResponse({
      schedules: [
        {
          id: '1',
          ownerId: '1',
          name: TEXT[language].schedule,
          workingDays: ['monday', 'tuesday', 'wednesday', 'thursday', 'friday'],
          startTime: '09:00',
          endTime: '17:30',
          breakMinutes: 30,
          contractedHoursPerWeek: 40,
        },
      ],
      total: 1,
    })
  );
  await read('/hr/leave/v1/requests', () =>
    encodeListLeaveRequestsResponse({ requests: [], total: 0, limit: 100, offset: 0 })
  );

  // Flow layout.
  await read('/flow/setting/v1/settings', () =>
    encodeGetUserSettingsResponse({
      taskAssigned: true,
      taskComments: true,
      mentions: true,
      statusChanges: true,
      weeklyDigest: false,
      emailNotifications: true,
    })
  );
  await read('/flow/notification/v1/notifications', () =>
    encodeListNotificationsResponse({
      notifications: data.notifications,
      pagination: page1(data.notifications.length),
    })
  );
  await read('/flow/label/v2/labels', () =>
    encodeListLabelsResponse({ labels: data.labels, pagination: page1(data.labels.length) })
  );
  await read('/flow/view/v2/views', () =>
    encodeListViewsResponse({ views: data.views, pagination: page1(data.views.length) })
  );

  // Projects.
  await read('/flow/project/v2/projects', () =>
    encodeListProjectsResponse({
      projects: data.projects,
      pagination: page1(data.projects.length),
    })
  );
  await read('/flow/project/v2/projects/archived', () =>
    encodeListArchivedProjectsResponse({
      projects: data.archivedProjects,
      pagination: page1(data.archivedProjects.length),
    })
  );
  await read('/flow/project/v2/projects/members', (url) => {
    const members = inProject(
      data.projects.flatMap((project) =>
        data.members.map((member) => ({ ...member, projectId: project.id }))
      ),
      url
    );
    return encodeListProjectMembersResponse({ members, pagination: page1(members.length) });
  });
  await read('/flow/project/v2/projects/:id', (_url, [id]) => {
    const project = [...data.projects, ...data.archivedProjects].find((row) => row.id === id);
    return project ? encodeGetProjectResponse({ project }) : null;
  });
  // Nobody has changed a view, so every screen shows its defaults.
  for (const view of ['board', 'list-columns', 'list-groups']) {
    await read(`/flow/project/v2/projects/:id/view-settings/${view}`, () =>
      encodeGetProjectViewSettingsResponse({})
    );
  }
  await read('/flow/project/v2/projects/:id/labour-cost', (_url, [projectId]) =>
    encodeGetProjectLabourCostResponse({
      cost: {
        projectId,
        costMinorUnits: '184000',
        costedMinutes: '2760',
        uncostedMinutes: '240',
        uncostedEmployeeCount: 1,
      },
    })
  );
  await read('/flow/status/v2/statuses', (url) =>
    encodeListStatusesResponse({ statuses: inProject(data.statuses, url) })
  );
  await read('/flow/field/v2/fields', (url) =>
    encodeListFieldsResponse({ fields: inProject(data.fields, url) })
  );
  await read('/flow/milestone/v2/milestones', (url) => {
    const milestones = inProject(data.milestones, url);
    return encodeListMilestonesResponse({ milestones, pagination: page1(milestones.length) });
  });

  // The project dashboard is an Insights panel. Invoices are left out, as for
  // a viewer who may not see finance.
  await read('/insights/setting/v1/settings', () =>
    encodeGetInsightsSettingsResponse({
      settings: { defaultPeriod: 'month', currency: 'USD', timezone: 'Asia/Beirut' },
    })
  );
  await read('/insights/dashboard/v1/projects/:id', (_url, [projectId]) => {
    const project = data.projects.find((row) => row.id === projectId);
    if (!project) return null;
    const tasks = data.tasks.filter((task) => task.projectId === projectId && !task.archived);
    const done = tasks.filter((task) => task.status === 'done');
    const today = flowDay(0, options.now ?? FLOW_NOW);
    const overdue = tasks.filter(
      (task) => task.status !== 'done' && task.dueDate && task.dueDate < today
    );
    return encodeGetProjectDashboardResponse({
      project: {
        projectId,
        projectName: project.name,
        status: project.status,
        visibility: project.visibility,
      },
      progress: {
        totalTasks: String(tasks.length),
        completedTasks: String(done.length),
        percent: tasks.length ? Math.round((done.length / tasks.length) * 100) : 0,
      },
      overdueTaskCount: String(overdue.length),
      overdueTasks: overdue.map((task) => ({
        taskId: task.id,
        title: task.title,
        dueDate: task.dueDate,
        assigneeId: task.assigneeId,
        assigneeName: task.assigneeName,
      })),
      hours: {
        thisMonth: { value: '1260', deltaPct: 12 },
        priorMinutes: '1125',
        allTimeMinutes: '3000',
      },
    });
  });

  // Cycles.
  await read('/flow/cycle/v2/cycles', (url) => {
    const cycles = inProject(data.cycles, url);
    return encodeListCyclesResponse({ cycles, pagination: page1(cycles.length) });
  });
  await read('/flow/cycle/v2/cycles/:id', (_url, [id]) => {
    const cycle = data.cycles.find((row) => row.id === id);
    return cycle ? encodeGetCycleResponse({ cycle }) : null;
  });
  await read('/flow/cycle/v2/cycles/:id/capacity', (_url, [cycleId]) => {
    const inCycle = data.tasks.filter((task) => task.cycleId === cycleId && !task.archived);
    const minutes = (tasks: FlowTask[]) =>
      tasks.reduce((sum, task) => sum + (task.estimatedHours ?? 0) * 60, 0);
    const unassigned = inCycle.filter((task) => !task.assigneeId);
    return encodeGetCycleCapacityResponse({
      members: data.members.map((member) => {
        const mine = inCycle.filter((task) => task.assigneeId === member.userId);
        return {
          userId: member.userId,
          name: member.name,
          workingDays: 10,
          leaveDays: 0,
          availableMinutes: 4800,
          committedMinutes: minutes(mine),
          taskCount: mine.length,
        };
      }),
      leaveApplied: true,
      minutesPerDay: 480,
      unassignedMinutes: minutes(unassigned),
      unassignedCount: unassigned.length,
    });
  });
  await read('/flow/cycle/v2/cycles/:id/unfinished-tasks', (_url, [cycleId]) => {
    const tasks = data.tasks
      .filter((task) => task.cycleId === cycleId && task.status !== 'done')
      .map((task) => ({ taskId: task.id, title: task.title, archived: task.archived }));
    return encodeListUnfinishedCycleTasksResponse({ tasks, pagination: page1(tasks.length) });
  });

  // Tasks.
  await read('/flow/task/v2/tasks', (url) => {
    const tasks = inProject(data.tasks, url);
    return encodeListTasksResponse({ tasks, pagination: page1(tasks.length) });
  });
  await read('/flow/task/v2/tasks/my', () => {
    const tasks = data.tasks.filter((task) => task.assigneeId === FLOW_ME.id && !task.archived);
    return encodeGetMyTasksResponse({ tasks, pagination: page1(tasks.length) });
  });
  await read('/flow/task/v2/tasks/my-project', () =>
    encodeGetMyTasksProjectResponse({ projectId: data.projects[0]?.id })
  );
  await read('/flow/task/v2/tasks/epic-rollups', () =>
    encodeListEpicRollupsResponse({ epics: [] })
  );
  await read('/flow/task/v2/tasks/templates', () =>
    encodeListTaskTemplatesResponse({ templates: [] })
  );
  await read('/flow/task/v2/tasks/:id', (_url, [id]) => {
    const task = data.tasks.find((row) => row.id === id);
    if (!task) return null;
    const { subtasks = [], comments = [], activity = [] } = detail(id);
    return encodeGetTaskDetailResponse({ task, subtasks, comments, activity });
  });
  await read('/flow/task/v2/tasks/:id/subtasks', (_url, [id]) => {
    const subtasks = detail(id).subtasks ?? [];
    return encodeGetSubtasksResponse({ subtasks, pagination: page1(subtasks.length) });
  });
  await read('/flow/task/v2/tasks/:id/activity', (_url, [id]) =>
    encodeGetTaskActivityResponse({ activity: detail(id).activity ?? [] })
  );
  await read('/flow/task/v2/tasks/:id/attachments', (_url, [id]) =>
    encodeGetAttachmentsResponse({ attachments: detail(id).attachments ?? [] })
  );
  await read('/flow/task/v2/tasks/:id/time-logs', (_url, [id]) =>
    encodeGetTimeLogsResponse({ timeLogs: detail(id).timeLogs ?? [] })
  );
  await read('/flow/task/v2/tasks/:id/links', () => encodeListTaskLinksResponse({ links: [] }));
  await read('/flow/task/v2/tasks/:id/relations', () =>
    encodeListTaskRelationsResponse({ groups: [] })
  );
  await read('/flow/task/v2/mention-groups/tasks/:id', () =>
    encodeListMentionGroupsResponse({ groups: [] })
  );
  await read('/flow/task/v2/follows/tasks/:id', (_url, [id]) =>
    encodeTaskFollowResponse({
      following: detail(id).following ?? false,
      followers: detail(id).followers ?? 0,
    })
  );

  // Time.
  await read('/flow/time/v2/work-days', (url) => {
    const day = data.workDays.find(
      (row) => row.userId === FLOW_ME.id && row.date === url.searchParams.get('date')
    );
    if (!day) return encodeGetWorkDayResponse({});
    const { lines = [], ...workDay } = day;
    return encodeGetWorkDayResponse({ workDay, lines });
  });
  await read('/flow/time/v2/work-days/range', (url) => {
    const workDays = withoutLines(inRange(url).filter((day) => day.userId === FLOW_ME.id));
    return encodeListWorkDaysResponse({ workDays, pagination: page1(workDays.length) });
  });
  await read('/flow/time/v2/work-days/team', (url) => {
    const workDays = withoutLines(inRange(url));
    return encodeListTeamWorkDaysResponse({ workDays, pagination: page1(workDays.length) });
  });

  return data;
}
