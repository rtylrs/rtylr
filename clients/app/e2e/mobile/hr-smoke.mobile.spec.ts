import { test, expect } from '../fixtures';
import { encodeListTeamResponse } from '@voxire/voxie/hub/team/members/v1/types';
import {
  HR_PAYROLL_RUN_ID,
  HR_REVIEW_CYCLE_ID,
  HR_STAFF_ID,
  HR_TIMESHEET_ID,
  HR_URL,
  hrConfig,
  stubHrWorkspace,
  type HrWorkspace,
  type HrWorkspaceOptions,
} from './support/hr';
import {
  expectNoFailures,
  expectSmokeScreen,
  recordFailures,
  usd,
  type SmokeScreen,
} from './support/smoke';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

interface Screen extends SmokeScreen<HrWorkspace> {
  options?: HrWorkspaceOptions;
}

const fullName = (hr: HrWorkspace, index = 0): string =>
  `${hr.staff[index].firstName} ${hr.staff[index].lastName}`;
/** The server never turns equipment on, so these two screens are shut in production. */
const withEquipment: HrWorkspaceOptions = { config: hrConfig({ equipment_enabled: true }) };

const screens: Screen[] = [
  { path: '', heading: 'Headcount', shows: (hr) => hr.leaveTypes[0].name },
  {
    path: '/setup',
    heading: 'Set up your HR workspace',
    options: { config: hrConfig({ setup_completed_at: null }), setupSteps: [] },
  },
  { path: '/attendance', heading: 'Attendance', shows: () => '8h 8m' },
  { path: '/leave', heading: 'Leave', shows: (hr) => hr.leaveTypes[0].name },
  { path: '/leave/new', heading: 'New Leave Request', offers: (hr) => hr.leaveTypes[1].name },
  { path: '/my-schedule', heading: 'My Schedule', shows: (hr) => hr.mySchedule[1].name },
  { path: '/schedule', heading: 'Shift Schedule', shows: (hr) => fullName(hr) },
  {
    path: '/shifts/roster',
    heading: 'Roster Builder',
    shows: (hr) => fullName(hr, 1),
    // HR-M02: the week does not fit, and Sunday is past the edge.
    cutOff: (scope) => scope.getByText('Sun15', { exact: true }),
  },
  { path: '/shifts', heading: 'Shifts', shows: (hr) => fullName(hr) },
  { path: '/staff', heading: 'Staff Directory', shows: (hr) => fullName(hr, 1) },
  {
    path: `/staff/${HR_STAFF_ID}`,
    heading: 'Maria-Christina Abou Ghazaleh-Papadopoulos',
    shows: (hr) => hr.staff[0].phone,
  },
  {
    path: `/staff/${HR_STAFF_ID}/edit`,
    heading: 'Edit staff profile',
    offers: (hr) => hr.departments[0].name,
  },
  {
    path: '/staff/reporting-lines',
    heading: 'Reporting lines',
    shows: (hr) => fullName(hr, 1),
  },
  // HR-M14: longer names than this one are cut in the phone table.
  { path: '/employees', heading: 'Employee Directory', shows: (hr) => fullName(hr, 1) },
  {
    path: '/employees/new',
    heading: 'New Employee',
    offers: (hr) => hr.departments[1].name,
  },
  {
    path: `/employees/${HR_STAFF_ID}`,
    heading: 'Maria-Christina Abou Ghazaleh-Papadopoulos',
    shows: (hr) => hr.staff[0].email,
  },
  { path: '/departments', heading: 'Departments', shows: (hr) => hr.departments[2].name },
  { path: '/org-chart', heading: 'Org Chart', shows: (hr) => fullName(hr, 3) },
  { path: '/time', heading: 'Time Logging', shows: (hr) => hr.timeEntries[0].description },
  { path: '/timesheets', heading: 'Timesheets', shows: () => '40h 15m' },
  {
    path: `/timesheets/${HR_TIMESHEET_ID}`,
    heading: 'Mar 2 – Mar 8, 2026',
    shows: (hr) => hr.timeEntries[0].description,
  },
  {
    path: '/timesheets/approvals',
    heading: 'Timesheet Approvals',
    shows: () => `Employee #${HR_STAFF_ID}`,
  },
  { path: '/overtime', heading: 'Overtime', shows: (hr) => hr.overtimeRequests[0].reason },
  {
    path: '/calendar',
    heading: 'Time Off Calendar',
    shows: () => `Employee #${HR_STAFF_ID}`,
  },
  { path: '/time-off', heading: 'Leave', shows: (hr) => hr.leaveRequests[1].notes },
  { path: '/time-off/new', heading: 'New Leave Request', offers: (hr) => hr.leaveTypes[1].name },
  { path: '/reviews', heading: 'Performance Reviews', shows: (hr) => fullName(hr) },
  { path: '/reviews/new', heading: 'New performance review', offers: (hr) => fullName(hr) },
  { path: '/one-on-ones', heading: '1-on-1s', shows: () => 'Barista training' },
  { path: '/performance', heading: 'Performance', shows: (hr) => hr.reviewCycles[0].name },
  {
    path: `/performance/cycles/${HR_REVIEW_CYCLE_ID}`,
    heading: 'First half 2026 performance review',
    shows: () => `#${HR_STAFF_ID}`,
  },
  { path: '/performance/my-review', heading: 'My Review', shows: (hr) => hr.goals[0].title },
  { path: '/performance/goals', heading: 'Goals', shows: (hr) => hr.goals[1].title },
  { path: '/onboarding', heading: 'Onboarding', shows: () => '33%' },
  {
    path: '/onboarding/templates',
    heading: 'Checklist Templates',
    shows: (hr) => hr.checklistTemplates[0].name,
  },
  { path: '/offboarding', heading: 'Offboarding', shows: (hr) => hr.offboardingTasks[0].task },
  { path: '/training', heading: 'Training', shows: (hr) => hr.courses[0].name },
  {
    path: '/payroll',
    heading: 'Payroll',
    shows: (hr) => usd(hr.payrollRuns.reduce((sum, run) => sum + (run.totalGross ?? 0), 0)),
  },
  {
    path: `/payroll/${HR_PAYROLL_RUN_ID}`,
    heading: '2026-02-01, 2026-02-28',
    shows: (hr) => usd(hr.payrollRuns[0].totalGross),
  },
  {
    path: '/payroll/my-payslips',
    heading: 'My Pay Slips',
    shows: () => '2026-02-01, 2026-02-28',
  },
  {
    path: `/payroll/my-payslips/view?runId=${HR_PAYROLL_RUN_ID}`,
    heading: 'Pay Slip',
    shows: () => '$1,974.90',
  },
  { path: '/benefits', heading: 'Benefits & Perks', shows: (hr) => hr.benefits[1].name },
  {
    path: '/equipment',
    heading: 'Equipment',
    shows: (hr) => hr.equipmentRequests[0].description,
    options: withEquipment,
  },
  {
    path: '/equipment/assets',
    heading: 'Asset Register',
    shows: (hr) => hr.assets[0].name,
    options: withEquipment,
  },
  { path: '/documents', heading: 'Documents', shows: (hr) => hr.documents[0].name },
  { path: '/reports', heading: 'Reports', offers: (hr) => hr.departments[0].name },
  { path: '/operations', heading: 'Operations', shows: () => '348h' },
];

const arabicScreens: Screen[] = [
  { path: '/staff', heading: 'دليل الموظفين', shows: (hr) => fullName(hr) },
  { path: '/leave', heading: 'الإجازات', shows: (hr) => hr.leaveTypes[0].name },
];

for (const language of ['en', 'ar'] as const) {
  test.describe(`hr screens in ${language}`, () => {
    for (const screen of language === 'en' ? screens : arabicScreens) {
      test(`${screen.path || '/'} opens with its heading and data`, async ({ page, context }) => {
        const unstubbed = await recordUnstubbedCalls(context);
        const failures = recordFailures(page);
        const hr = await stubHrWorkspace(page, context, { ...screen.options, language });
        if (screen.path === '/employees/new') {
          await page.route('**/hub/team/members/v1/members?*', (route) => {
            if (route.request().method() !== 'GET') return route.fallback();
            const params = new URL(route.request().url()).searchParams;
            if (params.get('page') !== '1' || params.get('page_size') !== '50') {
              return route.fallback();
            }
            return route.fulfill({
              json: encodeListTeamResponse({
                users: [
                  { id: '58742', fullName: 'Lee Chen', email: 'lee@example.com', isActive: true },
                ],
                total: 1,
              }),
            });
          });
        }
        await page.goto(`${HR_URL}${screen.path}`);

        await expect(page.locator('html')).toHaveAttribute(
          'dir',
          language === 'ar' ? 'rtl' : 'ltr'
        );
        await expectSmokeScreen(page, screen, hr);
        if (screen.path === '/employees/new') {
          const member = page.getByRole('combobox', { name: 'Team member (optional)' });
          await expect(
            member.getByRole('option', { name: 'Lee Chen (lee@example.com)', exact: true })
          ).toBeEnabled();
          await member.selectOption('58742');
          await expect(member).toHaveValue('58742');
        }
        await expectNoUnstubbedCalls(page, unstubbed);
        await expectNoFailures(page, failures);
      });
    }
  });
}
