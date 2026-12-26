import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { createInstance } from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import hrCommon from '../../locales/en/hrCommon.json';
import hrLeave from '../../locales/en/hrLeave.json';
import { canAccessHrPath, hrNavItems } from '../../navigation';

const mocks = vi.hoisted(() => ({
  useUserStore: vi.fn(),
  effectiveAccess: undefined as unknown,
  useListLeaveRequests: vi.fn(),
  useListLeaveTypes: vi.fn(),
  useListLeaveBalances: vi.fn(),
  useListAllLeaveBalances: vi.fn(),
  useListEmployees: vi.fn(),
  useMyEmployeeId: vi.fn(),
  approveMutate: vi.fn(),
  navigate: vi.fn(),
  hash: '',
}));

vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: Object.assign(mocks.useUserStore, {
    getState: () => ({
      user: { effectiveAccess: mocks.effectiveAccess },
      effectiveAccess: mocks.effectiveAccess,
    }),
  }),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, to }: { children: React.ReactNode; to: string }) => (
    <a href={to}>{children}</a>
  ),
  useNavigate: () => mocks.navigate,
  useLocation: () => mocks.hash,
}));

vi.mock('../../shared/hooks/queries/useLeave', () => ({
  useListLeaveRequests: mocks.useListLeaveRequests,
  useListLeaveTypes: mocks.useListLeaveTypes,
  useListLeaveBalances: mocks.useListLeaveBalances,
  useListAllLeaveBalances: mocks.useListAllLeaveBalances,
  useApproveLeave: () => ({ mutate: mocks.approveMutate }),
}));

vi.mock('../../shared/hooks/queries/useEmployees', () => ({
  useListEmployees: mocks.useListEmployees,
}));

vi.mock('../staff/useStaff', () => ({
  useStaff: () => ({
    data: [
      { id: 1, name: 'Fadi Karam', email: 'Fadi@example.test' },
      { id: 2, name: 'Nadine Saab', email: 'nadine@example.test' },
    ],
  }),
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useMyEmployeeId: mocks.useMyEmployeeId,
}));

import Leave from './Leave';

async function renderLeave() {
  const i18n = createInstance();
  await i18n.init({
    lng: 'en',
    resources: { en: { hrCommon: { hrCommon, hrLeave } } },
  });
  return render(
    <I18nextProvider i18n={i18n}>
      <Leave />
    </I18nextProvider>
  );
}

describe('Leave page and unified navigation', () => {
  beforeEach(() => {
    mocks.hash = '';
    mocks.useUserStore.mockReset();
    mocks.useListLeaveRequests.mockReset();
    mocks.useListLeaveTypes.mockReset();
    mocks.useListLeaveBalances.mockReset();
    mocks.useListAllLeaveBalances.mockReset();
    mocks.useListEmployees.mockReset();
    mocks.useMyEmployeeId.mockReset();
    mocks.approveMutate.mockReset();
    mocks.navigate.mockReset();
    mocks.useListLeaveTypes.mockReturnValue({
      data: [{ id: '10', name: 'Annual Leave 2026' }],
      isLoading: false,
    });
    mocks.useListLeaveBalances.mockReturnValue({
      data: [
        {
          leaveTypeId: '10',
          entitledDays: 15,
          usedDays: 0,
          pendingDays: 1,
          remainingDays: 14,
        },
      ],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: vi.fn(),
    });
    mocks.useListAllLeaveBalances.mockReturnValue({
      data: [],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: vi.fn(),
    });
    mocks.useListEmployees.mockReturnValue({
      data: {
        employees: [
          { id: '41', email: 'fadi@example.test' },
          { id: '99', email: 'nadine@example.test' },
          { id: '1', email: 'former@example.test', displayName: 'Former employee' },
        ],
      },
      isLoading: false,
    });
    mocks.useUserStore.mockImplementation(
      (
        selector: (state: {
          user: { effectiveAccess: unknown };
          effectiveAccess: unknown;
        }) => unknown
      ) =>
        selector({
          user: { effectiveAccess: mocks.effectiveAccess },
          effectiveAccess: mocks.effectiveAccess,
        })
    );
  });

  it('shows a pending request to its employee without Team Leave tab or approval buttons', async () => {
    mocks.hash = 'pending-approvals';
    mocks.effectiveAccess = createEffectiveAccess('hr', { permissions: ['hr:time_off:request'] });
    mocks.useMyEmployeeId.mockReturnValue({ data: 41 });
    mocks.useListLeaveRequests.mockReturnValue({
      data: [
        {
          id: '101',
          employeeId: '41',
          leaveTypeId: '10',
          startDate: '2026-12-12',
          endDate: '2026-12-12',
          totalDays: 1,
          status: 'pending',
          notes: 'Family event',
        },
      ],
      isLoading: false,
    });

    await renderLeave();

    expect(screen.getByText('Family event')).toBeVisible();
    expect(screen.getAllByText('Annual Leave 2026').length).toBeGreaterThanOrEqual(2);
    expect(screen.queryByRole('button', { name: hrLeave.tabs.teamLeave })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: hrCommon.approve })).not.toBeInTheDocument();
    expect(mocks.useListEmployees).toHaveBeenCalledWith(
      { limit: 100, offset: 0 },
      { enabled: false }
    );
  });

  it('names the employee from the request itself when the employee list is not loaded', async () => {
    mocks.effectiveAccess = createEffectiveAccess('hr', { permissions: ['hr:time_off:request'] });
    mocks.useMyEmployeeId.mockReturnValue({ data: 41 });
    mocks.useListEmployees.mockReturnValue({ data: undefined, isLoading: false });
    mocks.useListLeaveRequests.mockReturnValue({
      data: [
        {
          id: '102',
          employeeId: '41',
          employeeName: 'Fadi Karam',
          leaveTypeId: '10',
          startDate: '2026-12-14',
          endDate: '2026-12-14',
          totalDays: 1,
          status: 'pending',
        },
      ],
      isLoading: false,
    });

    await renderLeave();

    expect(screen.getByText('Fadi Karam')).toBeVisible();
    expect(screen.queryByText(/#41/)).not.toBeInTheDocument();
  });

  it('lets an HR Admin inspect all employees balances and approve others requests on Team Leave', async () => {
    mocks.effectiveAccess = createEffectiveAccess('hr', {
      permissions: ['hr:time_off:request', 'hr:time_off:approve', 'hr:employees:view'],
    });
    mocks.useMyEmployeeId.mockReturnValue({ data: 99 });
    mocks.useListAllLeaveBalances.mockReturnValue({
      data: [
        {
          employeeId: '41',
          leaveTypeId: '10',
          entitledDays: 15,
          usedDays: 2,
          pendingDays: 1,
          remainingDays: 12,
        },
        {
          employeeId: '99',
          leaveTypeId: '10',
          entitledDays: 20,
          usedDays: 5,
          pendingDays: 1,
          remainingDays: 14,
        },
      ],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: vi.fn(),
    });
    mocks.useListLeaveRequests.mockImplementation((params?: { employeeId?: string }) => ({
      data:
        params?.employeeId === '99'
          ? [
              {
                id: '102',
                employeeId: '99',
                leaveTypeId: '10',
                startDate: '2026-12-18',
                endDate: '2026-12-18',
                totalDays: 1,
                status: 'pending',
                notes: 'Own leave',
              },
            ]
          : params?.employeeId === '41'
            ? [
                {
                  id: '101',
                  employeeId: '41',
                  leaveTypeId: '10',
                  startDate: '2026-12-12',
                  endDate: '2026-12-12',
                  totalDays: 1,
                  status: 'pending',
                  notes: 'Employee leave',
                },
              ]
            : [
                {
                  id: '101',
                  employeeId: '41',
                  leaveTypeId: '10',
                  startDate: '2026-12-12',
                  endDate: '2026-12-12',
                  totalDays: 1,
                  status: 'pending',
                  notes: 'Employee leave',
                },
                {
                  id: '102',
                  employeeId: '99',
                  leaveTypeId: '10',
                  startDate: '2026-12-18',
                  endDate: '2026-12-18',
                  totalDays: 1,
                  status: 'pending',
                  notes: 'Own leave',
                },
              ],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: vi.fn(),
    }));

    await renderLeave();

    // My Leave tab shows only own request
    expect(screen.getByText('Own leave')).toBeVisible();
    expect(screen.queryByText('Employee leave')).not.toBeInTheDocument();

    // Switch to Team Leave tab
    fireEvent.click(screen.getByText(hrLeave.tabs.teamLeave));
    expect(screen.queryByRole('option', { name: 'Former employee' })).not.toBeInTheDocument();
    expect(screen.getByRole('option', { name: 'Fadi Karam' })).toHaveValue('41');

    expect(screen.getByText(hrLeave.team.balancesTitle)).toBeVisible();
    expect(screen.getByText(hrLeave.team.requestsTitle)).toBeVisible();
    expect(screen.getAllByText('Fadi Karam').length).toBeGreaterThanOrEqual(2);
    expect(screen.getAllByText('Nadine Saab').length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText('Employee leave')).toBeVisible();
    expect(screen.getByText('Own leave')).toBeVisible();

    // Only another employee's pending request gets Approve/Reject (self-approval hidden)
    const approveButtons = screen.getAllByRole('button', { name: hrCommon.approve });
    expect(approveButtons).toHaveLength(1);
    fireEvent.click(approveButtons[0]);
    fireEvent.click(screen.getByRole('button', { name: hrCommon.approve }));
    expect(mocks.approveMutate).toHaveBeenCalledWith({
      requestId: '101',
      body: { approved: true },
    });

    // Filtering by employee narrows requests and loads single-employee LeaveBalances
    fireEvent.change(screen.getByLabelText(hrLeave.team.filterByEmployee), {
      target: { value: '41' },
    });
    expect(screen.getByText('Employee leave')).toBeVisible();
    expect(screen.queryByText('Own leave')).not.toBeInTheDocument();
    expect(mocks.useListLeaveBalances).toHaveBeenCalledWith('41', expect.any(Number));
  });

  it('exposes one Leave menu item while keeping /hr/time-off routes accessible to requesters', () => {
    const leavePaths = hrNavItems
      .map((item) => item.path)
      .filter((path) => path === '/hr/leave' || path === '/hr/time-off');
    expect(leavePaths).toEqual(['/hr/leave']);

    const requester = {
      effectiveAccess: createEffectiveAccess('hr', { permissions: ['hr:time_off:request'] }),
    } as Parameters<typeof canAccessHrPath>[0];
    const withoutLeavePerm = {
      effectiveAccess: createEffectiveAccess('hr', { permissions: [] }),
    } as Parameters<typeof canAccessHrPath>[0];

    expect(canAccessHrPath(requester, '/hr/time-off')).toBe(true);
    expect(canAccessHrPath(requester, '/hr/time-off/new')).toBe(true);
    expect(canAccessHrPath(withoutLeavePerm, '/hr/time-off')).toBe(false);
    expect(canAccessHrPath(withoutLeavePerm, '/hr/time-off/new')).toBe(false);
  });
});
