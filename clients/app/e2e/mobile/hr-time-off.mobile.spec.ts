import { expect, test } from '../fixtures';
import {
  HR_ME_ID,
  HR_URL,
  hrDay,
  hrLeaveBalance,
  hrLeaveType,
  stubHrWorkspace,
} from './support/hr';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

test('Time Off submits the configured policy shown on the employee leave balance', async ({
  page,
  context,
}) => {
  const unstubbed = await recordUnstubbedCalls(context);
  const policy = hrLeaveType({ id: '823', name: 'Study leave' });
  await stubHrWorkspace(page, context, {
    language: 'en',
    leaveTypes: [hrLeaveType(), policy],
    leaveBalances: [hrLeaveBalance({ leaveTypeId: policy.id, remainingDays: 7 })],
    leaveRequests: [],
  });
  await page.route('**/hr/leave/v1/requests', (route) =>
    route.request().method() === 'POST' ? route.fulfill({ json: {} }) : route.fallback()
  );

  await page.goto(`${HR_URL}/time-off/new`);
  const types = page.locator('select').filter({ has: page.locator('option[value="823"]') });
  await expect(types.locator('option')).toHaveText([
    'Select a leave type',
    'Annual leave',
    'Study leave',
  ]);
  await types.selectOption({ label: 'Study leave' });
  await expect(page.getByText('7 days left', { exact: true })).toBeVisible();
  const day = hrDay(5);
  const dates = page.locator('input[type="date"]');
  await dates.first().fill(day);
  await dates.last().fill(day);
  const submitted = page.waitForRequest(
    (req) => req.method() === 'POST' && req.url().endsWith('/hr/leave/v1/requests')
  );
  await page.getByRole('button', { name: 'Submit Request' }).click();
  expect((await submitted).postDataJSON()).toMatchObject({
    employee_id: HR_ME_ID,
    leave_type_id: policy.id,
    start_date: day,
    end_date: day,
    total_days: 1,
  });
  await expect(page).toHaveURL(`${HR_URL}/leave`);
  await expect(page.getByText('Study leave', { exact: true })).toBeVisible();
  await expectNoUnstubbedCalls(page, unstubbed);
});
