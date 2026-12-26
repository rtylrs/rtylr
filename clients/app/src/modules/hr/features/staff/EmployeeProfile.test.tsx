import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

const mocks = vi.hoisted(() => ({
  navigate: vi.fn(),
  effectiveAccess: undefined as unknown,
  useStaffById: vi.fn(),
  useDocuments: vi.fn(),
  useTrainingProgress: vi.fn(),
  useBenefitEnrollments: vi.fn(),
  useMyEmployeeId: vi.fn(),
  useListEmployees: vi.fn(),
  useListLeaveBalances: vi.fn(),
  useListLeaveTypes: vi.fn(),
}));

vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: Object.assign(
    (
      selector: (state: { user: { effectiveAccess: unknown }; effectiveAccess: unknown }) => unknown
    ) =>
      selector({
        user: { effectiveAccess: mocks.effectiveAccess },
        effectiveAccess: mocks.effectiveAccess,
      }),
    {
      getState: () => ({
        user: { effectiveAccess: mocks.effectiveAccess },
        effectiveAccess: mocks.effectiveAccess,
      }),
    }
  ),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('react-i18next', async () => {
  const { default: staff } = await import('../../locales/en/hrStaff.json');
  return {
    useTranslation: () => ({
      i18n: { language: 'en' },
      t: (key: string, options?: { date: string }) =>
        key === 'hrStaff.profile.hiredOn' && options
          ? staff.profile.hiredOn.replace('{{date}}', options.date)
          : key,
    }),
  };
});

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, to }: { children: React.ReactNode; to: string }) => (
    <a href={to}>{children}</a>
  ),
  useNavigate: () => mocks.navigate,
  useParams: () => ({ id: '1' }),
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useStaffById: mocks.useStaffById,
  useDocuments: mocks.useDocuments,
  useTrainingProgress: mocks.useTrainingProgress,
  useBenefitEnrollments: mocks.useBenefitEnrollments,
  useMyEmployeeId: mocks.useMyEmployeeId,
}));

vi.mock('../../shared/hooks/queries/useEmployees', () => ({
  useListEmployees: mocks.useListEmployees,
}));

vi.mock('../../shared/hooks/queries/useLeave', () => ({
  useListLeaveBalances: mocks.useListLeaveBalances,
  useListLeaveTypes: mocks.useListLeaveTypes,
}));

import EmployeeProfile from './EmployeeProfile';
import { canAccessHrPath } from '../../navigation';

const STAFF = {
  id: 1,
  name: 'Alex Chen',
  role: 'Server',
  department: 'FOH',
  employmentType: 'Full-time',
  status: 'Active',
  email: 'alex@rtylr.com',
  phone: '+961 3 000 000',
  address: '12 Test Street, Beirut',
  startDate: '2024-03-01',
  emergencyContactName: 'Dana Chen',
  emergencyContactPhone: '+961 3 111 111',
};

describe('EmployeeProfile empty states', () => {
  beforeEach(() => {
    mocks.navigate.mockReset();
    mocks.effectiveAccess = undefined;
    mocks.useStaffById.mockReset();
    mocks.useDocuments.mockReset();
    mocks.useTrainingProgress.mockReset();
    mocks.useBenefitEnrollments.mockReset();
    mocks.useMyEmployeeId.mockReset();
    mocks.useListEmployees.mockReset();
    mocks.useListLeaveBalances.mockReset();
    mocks.useListLeaveTypes.mockReset();

    mocks.useDocuments.mockReturnValue({ data: [] });
    mocks.useTrainingProgress.mockReturnValue({ data: [] });
    mocks.useBenefitEnrollments.mockReturnValue({ data: [] });
    mocks.useMyEmployeeId.mockReturnValue({ data: undefined });
    mocks.useListEmployees.mockReturnValue({ data: { employees: [] } });
    mocks.useListLeaveBalances.mockReturnValue({
      data: [],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: vi.fn(),
    });
    mocks.useListLeaveTypes.mockReturnValue({ data: [] });
  });

  it.each(['2026-11-15T00:00:00Z', '2026-11-15'])('formats the hire date %s', (startDate) => {
    mocks.useStaffById.mockReturnValue({ data: { ...STAFF, startDate } });
    render(<EmployeeProfile />);
    expect(screen.getByText('Hired Nov 15, 2026')).toBeInTheDocument();
  });

  it('shows a not-found empty state and navigates back to staff on CTA click', () => {
    mocks.useStaffById.mockReturnValue({ data: undefined, isLoading: false });

    render(<EmployeeProfile />);

    expect(screen.getByText('hrStaff.profile.notFoundTitle')).toBeInTheDocument();
    expect(screen.getByText('hrStaff.profile.notFoundDescription')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'hrStaff.profile.backToStaff' }));

    expect(mocks.navigate).toHaveBeenCalledWith({ to: '/hr/staff' });
  });

  it('shows the documents, training and benefits empty states with working CTAs', () => {
    mocks.useStaffById.mockReturnValue({ data: STAFF, isLoading: false });

    render(<EmployeeProfile />);

    expect(screen.getByText('hrStaff.profile.noDocuments')).toBeInTheDocument();
    expect(screen.getByText('hrStaff.profile.noCourses')).toBeInTheDocument();
    expect(screen.getByText('hrStaff.profile.noBenefits')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'hrStaff.profile.goToDocuments' }));
    expect(mocks.navigate).toHaveBeenCalledWith({ to: '/hr/documents' });

    fireEvent.click(screen.getByRole('button', { name: 'hrStaff.profile.goToTraining' }));
    expect(mocks.navigate).toHaveBeenCalledWith({ to: '/hr/training' });

    fireEvent.click(screen.getByRole('button', { name: 'hrStaff.profile.goToBenefits' }));
    expect(mocks.navigate).toHaveBeenCalledWith({ to: '/hr/benefits' });
  });

  it('does not show the documents empty state once documents exist for this staff member', () => {
    mocks.useStaffById.mockReturnValue({ data: STAFF, isLoading: false });
    mocks.useDocuments.mockReturnValue({
      data: [
        {
          id: 1,
          staffId: 1,
          name: 'Contract.pdf',
          type: 'PDF',
          sizeKb: 120,
          uploadedAt: '2026-01-01',
        },
      ],
    });

    render(<EmployeeProfile />);

    expect(screen.queryByText('hrStaff.profile.noDocuments')).not.toBeInTheDocument();
    expect(screen.getByText('Contract.pdf')).toBeInTheDocument();
  });

  it('shows leave balances on the profile for HR approvers and hides them otherwise', () => {
    mocks.useStaffById.mockReturnValue({ data: STAFF, isLoading: false });
    mocks.useListEmployees.mockReturnValue({
      data: { employees: [{ id: '41', email: 'alex@rtylr.com' }] },
    });
    mocks.useListLeaveTypes.mockReturnValue({
      data: [{ id: '10', name: 'Annual Leave' }],
    });
    mocks.useListLeaveBalances.mockReturnValue({
      data: [
        {
          leaveTypeId: '10',
          entitledDays: 15,
          usedDays: 3,
          pendingDays: 1,
          remainingDays: 11,
        },
      ],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: vi.fn(),
    });

    const { rerender } = render(<EmployeeProfile />);
    expect(screen.queryByText('hrStaff.profile.leaveBalances')).not.toBeInTheDocument();

    mocks.effectiveAccess = createEffectiveAccess('hr', {
      permissions: ['hr:time_off:approve', 'hr:employees:view'],
    });
    rerender(<EmployeeProfile />);

    expect(screen.getByText('hrStaff.profile.leaveBalances')).toBeInTheDocument();
    expect(screen.getByText('Annual Leave')).toBeInTheDocument();
    expect(screen.getByText('11')).toBeInTheDocument();
    expect(mocks.useListLeaveBalances).toHaveBeenCalledWith('41', undefined);
  });
});

// These five values are returned by getStaff and were previously read from
// /hr/staff/detail, which no onion module serves, so they rendered empty for
// every employee. The suite could not see it: it set the profile hook to
// `{ data: undefined }`, which was also the permanent production value.
describe('EmployeeProfile contact details', () => {
  beforeEach(() => {
    mocks.navigate.mockReset();
    mocks.effectiveAccess = undefined;
    mocks.useStaffById.mockReset();
    mocks.useDocuments.mockReset();
    mocks.useTrainingProgress.mockReset();
    mocks.useBenefitEnrollments.mockReset();
    mocks.useMyEmployeeId.mockReset();
    mocks.useListEmployees.mockReset();
    mocks.useListLeaveBalances.mockReset();
    mocks.useListLeaveTypes.mockReset();

    mocks.useDocuments.mockReturnValue({ data: [] });
    mocks.useTrainingProgress.mockReturnValue({ data: [] });
    mocks.useBenefitEnrollments.mockReturnValue({ data: [] });
    mocks.useMyEmployeeId.mockReturnValue({ data: undefined });
    mocks.useListEmployees.mockReturnValue({ data: { employees: [] } });
    mocks.useListLeaveBalances.mockReturnValue({
      data: [],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: vi.fn(),
    });
    mocks.useListLeaveTypes.mockReturnValue({ data: [] });
    mocks.useStaffById.mockReturnValue({ data: STAFF, isLoading: false });
  });

  it('renders phone and address from the staff record', () => {
    render(<EmployeeProfile />);

    expect(screen.getByText('+961 3 000 000')).toBeInTheDocument();
    expect(screen.getByText('12 Test Street, Beirut')).toBeInTheDocument();
  });

  it('renders the emergency contact from the staff record', () => {
    render(<EmployeeProfile />);

    expect(screen.getByText('Dana Chen')).toBeInTheDocument();
    expect(screen.getByText('+961 3 111 111')).toBeInTheDocument();
  });

  it('falls back to a not-provided message when no emergency contact is stored', () => {
    mocks.useStaffById.mockReturnValue({
      data: { ...STAFF, emergencyContactName: undefined, emergencyContactPhone: undefined },
      isLoading: false,
    });

    render(<EmployeeProfile />);

    expect(screen.getByText('hrStaff.profile.emergencyNotProvided')).toBeInTheDocument();
  });
});

describe('EmployeeProfile edit access (T-718)', () => {
  beforeEach(() => {
    mocks.navigate.mockReset();
    mocks.effectiveAccess = undefined;
    mocks.useDocuments.mockReturnValue({ data: [] });
    mocks.useTrainingProgress.mockReturnValue({ data: [] });
    mocks.useBenefitEnrollments.mockReturnValue({ data: [] });
    mocks.useMyEmployeeId.mockReturnValue({ data: undefined });
    mocks.useListEmployees.mockReturnValue({ data: { employees: [] } });
    mocks.useListLeaveBalances.mockReturnValue({
      data: [],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: vi.fn(),
    });
    mocks.useListLeaveTypes.mockReturnValue({ data: [] });
    mocks.useStaffById.mockReturnValue({ data: STAFF, isLoading: false });
  });

  it('shows an Edit link for HR Admin and HR Manager and hides it for a plain employee', () => {
    mocks.effectiveAccess = createEffectiveAccess('hr', {
      permissions: ['hr:employees:view'],
    });
    const { rerender } = render(<EmployeeProfile />);
    expect(screen.queryByRole('link', { name: 'hrStaff.profile.edit' })).not.toBeInTheDocument();

    mocks.effectiveAccess = createEffectiveAccess('hr', {
      permissions: ['hr:employees:view', 'hr:employees:manage'],
    });
    rerender(<EmployeeProfile />);
    const editLink = screen.getByRole('link', { name: 'hrStaff.profile.edit' });
    expect(editLink).toHaveAttribute('href', '/hr/staff/1/edit');
  });

  it('gates /hr/staff/:id/edit behind hr:employees:manage in canAccessHrPath', () => {
    const plainEmployee = {
      effectiveAccess: createEffectiveAccess('hr', { permissions: ['hr:employees:view'] }),
    } as Parameters<typeof canAccessHrPath>[0];
    const hrManager = {
      effectiveAccess: createEffectiveAccess('hr', {
        permissions: ['hr:employees:view', 'hr:employees:manage'],
      }),
    } as Parameters<typeof canAccessHrPath>[0];
    const hrAdmin = {
      effectiveAccess: createEffectiveAccess('hr', {
        permissions: ['hr:employees:view', 'hr:employees:manage', 'hr:employees:sensitive_view'],
      }),
    } as Parameters<typeof canAccessHrPath>[0];

    expect(canAccessHrPath(plainEmployee, '/hr/staff/14/edit')).toBe(false);
    expect(canAccessHrPath(hrManager, '/hr/staff/14/edit')).toBe(true);
    expect(canAccessHrPath(hrAdmin, '/hr/staff/14/edit')).toBe(true);
  });
});
