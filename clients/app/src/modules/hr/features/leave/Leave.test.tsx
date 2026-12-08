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
  useMyEmployeeId: vi.fn(),
  approveMutate: vi.fn(),
  navigate: vi.fn(),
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
}));

vi.mock('../../shared/hooks/queries/useLeave', () => ({
  useListLeaveRequests: mocks.useListLeaveRequests,
  useListLeaveTypes: mocks.useListLeaveTypes,
  useListLeaveBalances: mocks.useListLeaveBalances,
  useApproveLeave: () => ({ mutate: mocks.approveMutate }),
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
    mocks.useUserStore.mockReset();
    mocks.useListLeaveRequests.mockReset();
    mocks.useListLeaveTypes.mockReset();
    mocks.useListLeaveBalances.mockReset();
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
      refetch: vi.fn(),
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

  it('shows a pending request to its employee without approval buttons', async () => {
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
    expect(screen.queryByRole('button', { name: hrCommon.approve })).not.toBeInTheDocument();
  });

  it('lets an approver approve another employee request while hiding self-approval', async () => {
    mocks.effectiveAccess = createEffectiveAccess('hr', {
      permissions: ['hr:time_off:request', 'hr:time_off:approve'],
    });
    mocks.useMyEmployeeId.mockReturnValue({ data: 99 });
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
    });

    await renderLeave();

    const approveButtons = screen.getAllByRole('button', { name: hrCommon.approve });
    expect(approveButtons).toHaveLength(1);
    fireEvent.click(approveButtons[0]);
    fireEvent.click(screen.getByRole('button', { name: hrCommon.approve }));
    expect(mocks.approveMutate).toHaveBeenCalledWith({
      requestId: '101',
      body: { approved: true },
    });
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
