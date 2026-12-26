import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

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

vi.mock('sonner', () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, to }: { children: React.ReactNode; to: string }) => (
    <a href={to}>{children}</a>
  ),
  useNavigate: () => mocks.navigate,
  useLocation: () => '',
}));

vi.mock('../../shared/hooks/queries/useLeave', () => ({
  useListLeaveRequests: mocks.useListLeaveRequests,
  useListLeaveTypes: mocks.useListLeaveTypes,
  useListLeaveBalances: mocks.useListLeaveBalances,
  useListAllLeaveBalances: () => ({ data: [], isLoading: false, isError: false, refetch: vi.fn() }),
  useApproveLeave: () => ({ mutate: mocks.approveMutate }),
}));

vi.mock('../../shared/hooks/queries/useEmployees', () => ({
  useListEmployees: () => ({ data: { employees: [] }, isLoading: false }),
}));

vi.mock('../staff/useStaff', () => ({
  useStaff: () => ({ data: [] }),
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useMyEmployeeId: mocks.useMyEmployeeId,
}));

import TimeOff from './TimeOff';

describe('TimeOff delegates to canonical Leave view', () => {
  beforeEach(() => {
    mocks.useUserStore.mockReset();
    mocks.useListLeaveRequests.mockReset();
    mocks.useListLeaveTypes.mockReset();
    mocks.useListLeaveBalances.mockReset();
    mocks.useMyEmployeeId.mockReset();
    mocks.approveMutate.mockReset();
    mocks.navigate.mockReset();
    mocks.effectiveAccess = createEffectiveAccess('hr', { permissions: ['hr:time_off:request'] });
    mocks.useListLeaveTypes.mockReturnValue({
      data: [{ id: '10', name: 'Annual Leave' }],
      isLoading: false,
    });
    mocks.useListLeaveBalances.mockReturnValue({ data: [], isLoading: false, refetch: vi.fn() });
    mocks.useMyEmployeeId.mockReturnValue({ data: 41 });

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

  it('shows the leave empty state when there are no canonical leave requests', () => {
    mocks.useListLeaveRequests.mockReturnValue({ data: [], isLoading: false });

    render(<TimeOff />);

    expect(screen.getByText('hrLeave.emptyTitle')).toBeInTheDocument();
    expect(screen.getByText('hrLeave.emptyDescription')).toBeInTheDocument();
  });

  it('shows a retryable error instead of the empty state when the fetch fails', () => {
    const refetch = vi.fn();
    mocks.useListLeaveRequests.mockReturnValue({
      data: undefined,
      isLoading: false,
      isError: true,
      isFetching: false,
      refetch,
    });

    render(<TimeOff />);

    expect(screen.queryByText('hrLeave.emptyTitle')).not.toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('hrCommon.loadError');

    fireEvent.click(screen.getByRole('button', { name: 'hrCommon.retry' }));

    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it('renders canonical leave requests with their leave type name', () => {
    mocks.useListLeaveRequests.mockReturnValue({
      data: [
        {
          id: '1',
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

    render(<TimeOff />);

    expect(screen.queryByText('hrLeave.emptyTitle')).not.toBeInTheDocument();
    expect(screen.getByText('Annual Leave')).toBeInTheDocument();
    expect(screen.getByText('Family event')).toBeInTheDocument();
  });
});
