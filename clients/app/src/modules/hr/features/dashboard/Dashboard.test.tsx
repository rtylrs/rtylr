import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { DashboardWidget } from '../../shared/schemas/dashboard';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

const mocks = vi.hoisted(() => ({
  useUserStore: vi.fn(),
  effectiveAccess: undefined as unknown,
  useGetDashboard: vi.fn(),
  useHRDashboard: vi.fn(),
  useUpdateWidgetLayout: vi.fn(),
  useStaff: vi.fn(),
  useExpiringDocuments: vi.fn(),
  useOvertimeAlerts: vi.fn(),
  useHrSettings: vi.fn(),
  useMyEmployeeId: vi.fn(),
  useListLeaveBalances: vi.fn(),
  useListLeaveTypes: vi.fn(),
  useHRConfigStore: vi.fn(),
  navigate: vi.fn(),
  refetchDashboardWidgets: vi.fn(),
  refetchLegacyDashboard: vi.fn(),
  refetchLeaveBalances: vi.fn(),
}));

vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: Object.assign(mocks.useUserStore, {
    getState: () => ({
      user: { effectiveAccess: mocks.effectiveAccess },
      effectiveAccess: mocks.effectiveAccess,
    }),
  }),
}));

vi.mock('./useDashboard', () => ({
  useGetDashboard: mocks.useGetDashboard,
  useHRDashboard: mocks.useHRDashboard,
  useUpdateWidgetLayout: mocks.useUpdateWidgetLayout,
}));

vi.mock('../staff/useStaff', () => ({
  useStaff: mocks.useStaff,
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useExpiringDocuments: mocks.useExpiringDocuments,
  useOvertimeAlerts: mocks.useOvertimeAlerts,
  useHrSettings: mocks.useHrSettings,
  useMyEmployeeId: mocks.useMyEmployeeId,
}));

vi.mock('../../shared/hooks/queries/useLeave', () => ({
  useListLeaveBalances: mocks.useListLeaveBalances,
  useListLeaveTypes: mocks.useListLeaveTypes,
}));

vi.mock('../../shared/stores/hrConfigStore', () => ({
  useHRConfigStore: mocks.useHRConfigStore,
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('@voxire/ui', () => ({
  ErrorBoundary: ({ children }: { children: React.ReactNode }) => <>{children}</>,
  EmptyState: ({
    title,
    action,
  }: {
    title: string;
    action?: { label: string; onClick: () => void };
  }) => (
    <div>
      <span>{title}</span>
      {action && (
        <button type="button" onClick={action.onClick}>
          {action.label}
        </button>
      )}
    </div>
  ),
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, to }: { children: React.ReactNode; to: string }) => (
    <a href={to}>{children}</a>
  ),
  useNavigate: () => mocks.navigate,
}));

vi.mock('motion/react', () => ({
  motion: {
    div: ({
      children,
      variants: _variants,
      initial: _initial,
      animate: _animate,
      ...rest
    }: React.HTMLAttributes<HTMLDivElement> & Record<string, unknown>) => (
      <div {...rest}>{children as React.ReactNode}</div>
    ),
  },
}));

vi.mock('../../shared/components/BirthdayWidget', () => ({ default: () => null }));
vi.mock('../../shared/components/AnniversaryWidget', () => ({ default: () => null }));
vi.mock('./widgets/HoursThisWeekWidget', () => ({
  default: () => <div data-testid="widget-hours_this_week" />,
}));
vi.mock('./widgets/LeaveBalanceWidget', () => ({
  default: ({ data }: { data: unknown }) => (
    <div data-testid="widget-leave_balance" data-payload={JSON.stringify(data)} />
  ),
}));
vi.mock('./widgets/UpcomingShiftsWidget', () => ({
  default: () => <div data-testid="widget-upcoming_shifts" />,
}));
vi.mock('./widgets/PendingApprovalsWidget', () => ({
  default: ({ data }: { data: unknown }) => (
    <div data-testid="widget-pending_approvals" data-payload={JSON.stringify(data)} />
  ),
}));
vi.mock('./widgets/TeamAttendanceTodayWidget', () => ({
  default: () => <div data-testid="widget-team_attendance" />,
}));
vi.mock('./widgets/HeadcountWidget', () => ({
  default: ({ data }: { data: unknown }) => (
    <div data-testid="widget-headcount" data-payload={JSON.stringify(data)} />
  ),
}));
vi.mock('./widgets/PayrollCostWidget', () => ({
  default: () => <div data-testid="widget-payroll_cost" />,
}));
vi.mock('./widgets/SetupCompletionWidget', () => ({
  default: () => <div data-testid="widget-setup_completion" />,
}));

import Dashboard from './Dashboard';

function setAccess(effectiveAccess: ReturnType<typeof createEffectiveAccess>): void {
  mocks.effectiveAccess = effectiveAccess;
  mocks.useUserStore.mockImplementation(
    (
      selector: (state: { user: { effectiveAccess: unknown }; effectiveAccess: unknown }) => unknown
    ) => selector({ user: { effectiveAccess }, effectiveAccess })
  );
}

describe('Dashboard compensation gating', () => {
  beforeEach(() => {
    mocks.useUserStore.mockReset();
    setAccess(createEffectiveAccess('hr', { isOwner: true }));
    mocks.useGetDashboard.mockReset();
    mocks.useHRDashboard.mockReset();
    mocks.useUpdateWidgetLayout.mockReset();
    mocks.useStaff.mockReset();
    mocks.useExpiringDocuments.mockReset();
    mocks.useOvertimeAlerts.mockReset();
    mocks.useHrSettings.mockReset();
    mocks.useMyEmployeeId.mockReset();
    mocks.useListLeaveBalances.mockReset();
    mocks.useListLeaveTypes.mockReset();
    mocks.useHRConfigStore.mockReset();
    mocks.navigate.mockReset();
    mocks.refetchDashboardWidgets.mockReset();
    mocks.refetchLegacyDashboard.mockReset();
    mocks.refetchLeaveBalances.mockReset();

    mocks.useGetDashboard.mockReturnValue({
      data: undefined,
      isLoading: false,
      refetch: mocks.refetchDashboardWidgets,
    });
    mocks.useHRDashboard.mockReturnValue({
      data: {
        totalStaff: 10,
        onShiftToday: 4,
        openPositions: 2,
        monthlyPayroll: 42000,
        recentActivity: [],
        todayAtGlance: { shiftsScheduled: 0, newApplications: 0, pendingApprovals: 0 },
      },
      isLoading: false,
      refetch: mocks.refetchLegacyDashboard,
    });
    mocks.useUpdateWidgetLayout.mockReturnValue({ mutate: vi.fn() });
    mocks.useStaff.mockReturnValue({ data: [] });
    mocks.useExpiringDocuments.mockReturnValue({ data: [] });
    mocks.useOvertimeAlerts.mockReturnValue({ data: [] });
    mocks.useHrSettings.mockReturnValue({ data: { currency: 'USD' } });
    mocks.useMyEmployeeId.mockReturnValue({ data: 42 });
    mocks.useListLeaveBalances.mockReturnValue({
      data: [],
      isLoading: false,
      refetch: mocks.refetchLeaveBalances,
    });
    mocks.useListLeaveTypes.mockReturnValue({ data: [] });
    mocks.useHRConfigStore.mockImplementation((selector: (state: { config: unknown }) => unknown) =>
      selector({ config: {} })
    );
  });

  it('hides the payroll stat and payroll widget for a staff-role user (default layout)', () => {
    setAccess(createEffectiveAccess('hr', { permissions: ['hr:employees:view'] }));

    render(<Dashboard />);

    expect(screen.queryByText('hrDashboard.stats.monthlyPayroll')).not.toBeInTheDocument();
    expect(screen.queryByTestId('widget-payroll_cost')).not.toBeInTheDocument();
    // Other default widgets are unaffected by the compensation gate.
    expect(screen.getByTestId('widget-headcount')).toBeInTheDocument();
  });

  it('shows the payroll stat and payroll widget for an admin-role user (default layout)', () => {
    setAccess(createEffectiveAccess('hr', { isAdmin: true }));

    render(<Dashboard />);

    expect(screen.getByText('hrDashboard.stats.monthlyPayroll')).toBeInTheDocument();
    expect(screen.getByTestId('widget-payroll_cost')).toBeInTheDocument();
  });

  it('shows the payroll stat and payroll widget for an owner-role user (default layout)', () => {
    setAccess(createEffectiveAccess('hr', { isOwner: true }));

    render(<Dashboard />);

    expect(screen.getByText('hrDashboard.stats.monthlyPayroll')).toBeInTheDocument();
    expect(screen.getByTestId('widget-payroll_cost')).toBeInTheDocument();
  });

  it('never renders the payroll widget for a staff-role user even if a stored layout includes it', () => {
    // Simulates a layout persisted before this permission check existed, or a
    // layout shared across roles - defense in depth against a stale/foreign
    // widget list still carrying the payroll_cost widget.
    const storedWidgets: DashboardWidget[] = [
      {
        id: 99,
        ownerId: 0,
        roleId: 0,
        widgetType: 'payroll_cost',
        positionX: 0,
        positionY: 0,
        width: 6,
        height: 1,
        config: {},
        createdAt: 0,
        updatedAt: 0,
      },
      {
        id: 100,
        ownerId: 0,
        roleId: 0,
        widgetType: 'headcount',
        positionX: 6,
        positionY: 0,
        width: 6,
        height: 1,
        config: {},
        createdAt: 0,
        updatedAt: 0,
      },
    ];
    mocks.useGetDashboard.mockReturnValue({
      data: { widgets: storedWidgets, data: {} },
      isLoading: false,
    });
    setAccess(createEffectiveAccess('hr', { permissions: ['hr:employees:view'] }));

    render(<Dashboard />);

    expect(screen.queryByTestId('widget-payroll_cost')).not.toBeInTheDocument();
    expect(screen.getByTestId('widget-headcount')).toBeInTheDocument();
  });

  it('shows the recent activity empty state and refetches the legacy dashboard on CTA click', () => {
    setAccess(createEffectiveAccess('hr', { isOwner: true }));

    render(<Dashboard />);

    expect(screen.getByText('hrDashboard.noActivity')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'hrCommon.refresh' }));

    expect(mocks.refetchLegacyDashboard).toHaveBeenCalledOnce();
  });

  it('shows the recent hires empty state and navigates to invite staff on CTA click', () => {
    setAccess(createEffectiveAccess('hr', { isOwner: true }));
    mocks.useStaff.mockReturnValue({ data: [] });

    render(<Dashboard />);

    expect(screen.getByText('hrDashboard.noRecentHires')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'hrStaff.inviteStaff' }));

    expect(mocks.navigate).toHaveBeenCalledWith({ to: '/hr/employees/new' });
  });

  it('does not show the recent hires empty state once staff exist', () => {
    setAccess(createEffectiveAccess('hr', { isOwner: true }));
    mocks.useStaff.mockReturnValue({
      data: [{ id: 1, name: 'Alex Chen', role: 'Server', department: 'FOH' }],
    });

    render(<Dashboard />);

    expect(screen.queryByText('hrDashboard.noRecentHires')).not.toBeInTheDocument();
  });

  it('hides admin quick actions, invite CTA, and overtime queries for a regular employee', () => {
    setAccess(createEffectiveAccess('hr', { permissions: ['hr:employees:view'] }));

    render(<Dashboard />);

    expect(screen.queryByText('hrDashboard.quickActionsTitle')).not.toBeInTheDocument();
    expect(screen.queryByText('hrDashboard.quickActions.addStaff')).not.toBeInTheDocument();
    expect(screen.queryByText('hrDashboard.quickActions.scheduleShift')).not.toBeInTheDocument();
    expect(screen.queryByText('hrDashboard.quickActions.runPayroll')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'hrStaff.inviteStaff' })).not.toBeInTheDocument();
    expect(mocks.useOvertimeAlerts).toHaveBeenCalledWith({ enabled: false });
    expect(mocks.useExpiringDocuments).toHaveBeenCalledWith(30, { enabled: true });
  });

  it('hydrates headcount, leave balance, and pending approval widgets from canonical hooks when widget data is empty', () => {
    setAccess(createEffectiveAccess('hr', { isOwner: true }));
    mocks.useHRDashboard.mockReturnValue({
      data: {
        totalStaff: 15,
        onShiftToday: 3,
        openPositions: 0,
        monthlyPayroll: 0,
        recentActivity: [],
        todayAtGlance: { shiftsScheduled: 3, newApplications: 0, pendingApprovals: 2 },
      },
      isLoading: false,
      refetch: mocks.refetchLegacyDashboard,
    });
    mocks.useStaff.mockReturnValue({
      data: [
        {
          id: 1,
          name: 'Maya Aoun',
          role: 'Finance Manager',
          department: 'Finance',
          email: 'maya@example.com',
          employmentType: 'Full-time',
          status: 'Active',
        },
        {
          id: 2,
          name: 'Jad Rizk',
          role: 'Stock Clerk',
          department: 'Ops',
          email: 'jad@example.com',
          employmentType: 'Part-time',
          status: 'Active',
        },
      ],
    });
    mocks.useListLeaveBalances.mockReturnValue({
      data: [
        {
          leaveTypeId: '3',
          entitledDays: 15,
          usedDays: 0,
          pendingDays: 1,
          remainingDays: 14,
        },
      ],
      isLoading: false,
      refetch: mocks.refetchLeaveBalances,
    });
    mocks.useListLeaveTypes.mockReturnValue({
      data: [{ id: '3', name: 'Annual Leave' }],
    });

    render(<Dashboard />);

    expect(JSON.parse(screen.getByTestId('widget-headcount').dataset.payload ?? 'null')).toEqual({
      total: 2,
      fullTime: 1,
      partTime: 1,
      contractors: 0,
      trend: 0,
    });
    expect(
      JSON.parse(screen.getByTestId('widget-leave_balance').dataset.payload ?? 'null')
    ).toEqual([{ type: 'Annual Leave', used: 0, entitled: 15, remaining: 14 }]);
    expect(
      JSON.parse(screen.getByTestId('widget-pending_approvals').dataset.payload ?? 'null')
    ).toEqual([{ type: 'hrNav.leave', count: 2, path: '/hr/leave' }]);
    expect(mocks.useOvertimeAlerts).toHaveBeenCalledWith({ enabled: true });
  });

  it('does not expose team pending approvals widget data to non-approvers', () => {
    setAccess(createEffectiveAccess('hr', { permissions: ['hr:employees:view'] }));
    mocks.useHRDashboard.mockReturnValue({
      data: {
        totalStaff: 15,
        onShiftToday: 0,
        openPositions: 0,
        monthlyPayroll: 0,
        recentActivity: [],
        todayAtGlance: { shiftsScheduled: 0, newApplications: 0, pendingApprovals: 3 },
      },
      isLoading: false,
      refetch: mocks.refetchLegacyDashboard,
    });

    render(<Dashboard />);

    expect(
      JSON.parse(screen.getByTestId('widget-pending_approvals').dataset.payload ?? 'null')
    ).toBeNull();
  });
});
