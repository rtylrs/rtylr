import type { FlowTask } from '@voxire/voxie/flow/task/v2/types';
import {
  FLOW_ACTIVE_CYCLE_ID,
  FLOW_ME,
  FLOW_PROJECT_ID,
  FLOW_TASK_IDS,
  flowDay,
  flowProject,
  flowTask,
  flowView,
  type FlowWorkspaceOptions,
} from './flow';
import type { MobileLanguage } from './session';

/** Every Work screen that draws its tasks with the shared `TaskRow`. */
export const TASK_ROW_SCREENS = [
  { name: 'team-tasks', path: '/team-tasks' },
  { name: 'my-tasks', path: '/my-issues' },
  { name: 'triage', path: '/triage' },
  { name: 'backlog', path: `/p/${FLOW_PROJECT_ID}/backlog` },
  { name: 'cycle', path: `/cycles/${FLOW_ACTIVE_CYCLE_ID}` },
  { name: 'views', path: '/views' },
];

export const ROW_TITLES = {
  longEnglish: '[Mobile] Confirm the delivery window with the landlord before the fit-out starts',
  longArabic: 'تأكيد موعد تسليم ماكينة الإسبريسو مع المالك قبل بدء تجهيز المطبخ في الفرع الجديد',
  shortEnglish: 'Print menus',
  shortArabic: 'طباعة القوائم',
};

export const ROW_EPIC = 'Open the Hamra branch before the summer season';

/** Tasks that carry everything a row can show, placed so all six screens list them. */
export function taskRowWorkspace(language: MobileLanguage): FlowWorkspaceOptions {
  const project = 'RTYLR Feedback';
  const common: FlowTask = {
    projectName: project,
    status: 'backlog',
    statusId: '1',
    statusName: 'Backlog',
    assigneeId: FLOW_ME.id,
    assigneeName: FLOW_ME.name,
    assigneeInitials: 'ST',
    cycleId: FLOW_ACTIVE_CYCLE_ID,
  };
  const rows: FlowTask[] = [
    { title: ROW_TITLES.longEnglish, labels: ['1', '2', '3'], dueDate: flowDay(-2) },
    { title: ROW_TITLES.longArabic, labels: ['1', '3'], dueDate: flowDay(5) },
    { title: ROW_TITLES.shortEnglish, labels: ['2'], dueDate: flowDay(1), priority: 'urgent' },
    {
      title: ROW_TITLES.shortArabic,
      labels: ['1'],
      dueDate: flowDay(9),
      taskType: 'bug',
      blockerCount: 2,
      waitingOn: 'Omar Khoury',
      epicId: '900',
      epicTitle: ROW_EPIC,
    },
  ];
  return {
    language,
    projects: [flowProject({ name: project })],
    tasks: rows.map((row, index) => flowTask({ ...common, id: FLOW_TASK_IDS[index], ...row })),
    views: [flowView({ name: project, filters: '{}' })],
  };
}
