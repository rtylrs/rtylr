import type { Locator } from '@playwright/test';
import { test, expect } from '../fixtures';
import {
  FLOW_ACTIVE_CYCLE_ID,
  FLOW_DETAIL_TASK_ID,
  FLOW_PROJECT_ID,
  FLOW_URL,
  stubFlowWorkspace,
  type FlowWorkspace,
} from './support/flow';

/** Locators that only show once the screen has drawn its heading and its stubbed data. */
type Shows = (scope: Locator, flow: FlowWorkspace) => Locator[];

const heading = (scope: Locator, name: string | RegExp | undefined): Locator =>
  scope.getByRole('heading', { name, exact: true });
const text = (scope: Locator, value: string | undefined): Locator => {
  if (!value) throw new Error('The stubbed dataset has no value to look for');
  // The Flow menu holds the same names while it is closed, so skip what is hidden.
  return scope.getByText(value, { exact: true }).filter({ visible: true }).first();
};
/**
 * A task row's title, which the phone squeezes to no width on these two
 * screens (WORK-M10 on My tasks, WORK-M05 on Views), so it is in the page but
 * not visible. Move both back to `text` when those are fixed.
 */
const squeezedTitle = (scope: Locator, flow: FlowWorkspace): Locator =>
  scope
    .locator('p')
    .getByText(flow.tasks[0].title ?? '', { exact: true })
    .first();
const titled =
  (title: string, data: (flow: FlowWorkspace) => string | undefined): Shows =>
  (scope, flow) => [heading(scope, title), text(scope, data(flow))];
const inProject =
  (data: (flow: FlowWorkspace) => string | undefined): Shows =>
  (scope, flow) => [heading(scope, flow.projects[0].name), text(scope, data(flow))];
const taskDetail: Shows = (scope, flow) => [
  scope.getByRole('textbox', { name: 'Task title' }),
  heading(scope, 'Attachments'),
  text(scope, flow.taskDetails[FLOW_DETAIL_TASK_ID].attachments?.[0].name),
  text(scope, flow.taskDetails[FLOW_DETAIL_TASK_ID].comments?.[0].content),
];
const firstTask = (flow: FlowWorkspace) => flow.tasks[0].title;
const project = `/p/${FLOW_PROJECT_ID}`;

interface Screen {
  path: string;
  drawer?: boolean;
  shows: Shows;
  /** Drawn but hidden by a known finding: asserted to be in the page only. */
  holds?: (scope: Locator, flow: FlowWorkspace) => Locator;
}

const screens: Screen[] = [
  {
    path: '/my-issues',
    shows: (scope, flow) => [heading(scope, 'My tasks'), text(scope, flow.labels[1].name)],
    holds: squeezedTitle,
  },
  {
    path: '/team-tasks',
    shows: (scope, flow) => [
      heading(scope, 'Team tasks'),
      heading(scope, new RegExp(`^${flow.members[1].name}`)),
    ],
  },
  { path: '/triage', shows: titled('Triage', (flow) => flow.tasks[7].title) },
  { path: '/projects', shows: titled('All projects', (flow) => flow.projects[1].name) },
  { path: project, shows: inProject(firstTask) },
  { path: `${project}/list`, shows: inProject(firstTask) },
  { path: `${project}/backlog`, shows: inProject((flow) => flow.cycles[1].name) },
  { path: `${project}/timeline`, shows: inProject(firstTask) },
  { path: `${project}/calendar`, shows: inProject(firstTask) },
  { path: `${project}/dashboard`, shows: inProject((flow) => flow.cycles[0].name) },
  {
    path: `${project}/settings`,
    shows: (scope, flow) => [
      heading(scope, 'Settings'),
      text(scope, flow.projects[0].name),
      text(scope, flow.projects[0].description),
    ],
  },
  { path: `/task/${FLOW_DETAIL_TASK_ID}`, shows: taskDetail },
  { path: `${project}?openTask=${FLOW_DETAIL_TASK_ID}`, drawer: true, shows: taskDetail },
  { path: '/cycles', shows: titled('Cycles', (flow) => flow.cycles[1].name) },
  {
    path: `/cycles/${FLOW_ACTIVE_CYCLE_ID}`,
    shows: (scope, flow) => [heading(scope, flow.cycles[0].name), text(scope, firstTask(flow))],
  },
  {
    path: '/views',
    shows: (scope, flow) => [heading(scope, flow.views[0].name), text(scope, '5 tasks')],
    holds: squeezedTitle,
  },
  { path: '/archive', shows: titled('Archive', (flow) => flow.tasks[12].title) },
  {
    path: '/time',
    shows: titled('My day', (flow) => flow.workDays[0].lines?.[0].description),
  },
  { path: '/time/reports', shows: titled('Reports', (flow) => flow.members[3].name) },
  { path: '/calendar', shows: titled('Calendar', firstTask) },
  { path: '/inbox', shows: titled('Inbox', (flow) => flow.notifications[0].taskTitle) },
];

for (const screen of screens) {
  test(`${screen.path} renders from the shared Flow stubs`, async ({ page, context }) => {
    const unanswered: string[] = [];
    page.on('response', (response) => {
      if (response.status() >= 400) {
        unanswered.push(`${response.status()} ${response.request().method()} ${response.url()}`);
      }
    });
    const flow = await stubFlowWorkspace(page, context);
    await page.goto(`${FLOW_URL}${screen.path}`);

    const scope = screen.drawer ? page.getByRole('dialog') : page.locator('main');
    for (const locator of screen.shows(scope, flow)) await expect(locator).toBeVisible();
    if (screen.holds) await expect(screen.holds(scope, flow)).toBeAttached();
    await page.waitForLoadState('networkidle');
    expect(unanswered, 'every request the screen makes is stubbed').toEqual([]);
  });
}
