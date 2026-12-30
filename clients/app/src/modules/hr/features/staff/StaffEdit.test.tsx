import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

const mocks = vi.hoisted(() => ({
  navigate: vi.fn(),
  effectiveAccess: undefined as unknown,
  userId: '50' as string | null,
  params: { id: '14' },
  useStaffRecord: vi.fn(),
  useDepartmentOptions: vi.fn(),
  useStaffReportingLines: vi.fn(),
  mutate: vi.fn(),
}));

vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: Object.assign(
    (
      selector: (state: {
        userId: string | null;
        user: { effectiveAccess: unknown };
        effectiveAccess: unknown;
      }) => unknown
    ) =>
      selector({
        userId: mocks.userId,
        user: { effectiveAccess: mocks.effectiveAccess },
        effectiveAccess: mocks.effectiveAccess,
      }),
    {
      getState: () => ({
        userId: mocks.userId,
        user: { effectiveAccess: mocks.effectiveAccess },
        effectiveAccess: mocks.effectiveAccess,
      }),
    }
  ),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, to }: { children: React.ReactNode; to: string }) => (
    <a href={to}>{children}</a>
  ),
  useNavigate: () => mocks.navigate,
  useParams: () => mocks.params,
}));

vi.mock('./useStaff', () => ({
  useStaffRecord: mocks.useStaffRecord,
  useDepartmentOptions: mocks.useDepartmentOptions,
  useStaffReportingLines: mocks.useStaffReportingLines,
  useUpdateStaff: () => ({
    mutate: mocks.mutate,
    isPending: false,
  }),
}));

import StaffEdit from './StaffEdit';
import HRPermissionGuard from '../../shared/components/HRPermissionGuard';

const STAFF_14 = {
  id: '14',
  ownerId: '1',
  userId: '99',
  departmentId: '0',
  managerStaffId: '0',
  firstName: 'Nadia',
  lastName: 'Haddad',
  email: 'nadia@example.com',
  phone: '+961 3 000 001',
  role: 'Barista',
  employmentType: 'full_time',
  status: 'active',
  salary: 2400,
  hourlyRate: 15,
  overtimeRate: 22.5,
  startDate: '2026-01-10T00:00:00Z',
  endDate: '',
  address: 'Hamra Street, Beirut',
  emergencyContactName: 'Karim Haddad',
  emergencyContactPhone: '+961 3 000 002',
  apps: '["hr"]',
  notes: 'Senior shift lead',
  photoUrl: 'https://example.com/nadia.png',
  bio: 'Morning shift',
  createdAt: '',
  updatedAt: '',
};

describe('StaffEdit (T-718)', () => {
  beforeEach(() => {
    mocks.navigate.mockReset();
    mocks.mutate.mockReset();
    mocks.userId = '50';
    mocks.params = { id: '14' };
    mocks.effectiveAccess = createEffectiveAccess('hr', {
      permissions: ['hr:employees:view', 'hr:employees:manage', 'hr:employees:sensitive_view'],
    });
    mocks.useStaffRecord.mockReturnValue({
      data: STAFF_14,
      isLoading: false,
      isError: false,
      error: null,
      isFetching: false,
      refetch: vi.fn(),
    });
    mocks.useDepartmentOptions.mockReturnValue({
      data: [{ id: 5, name: 'Cafe Ops' }],
    });
    mocks.useStaffReportingLines.mockReturnValue({
      data: [
        { id: 14, name: 'Nadia Haddad', managerStaffId: 0 },
        { id: 7, name: 'Rami Mansour', managerStaffId: 0 },
      ],
    });
  });

  it('lets an HR Admin edit all fields including sensitive details and saves with staff id 14', () => {
    render(<StaffEdit />);

    expect(screen.getByLabelText('hrStaff.edit.salary')).toHaveValue('2400');
    fireEvent.change(screen.getByLabelText('hrStaff.edit.role'), {
      target: { value: 'Cafe Lead' },
    });
    fireEvent.change(screen.getByLabelText('hrStaff.edit.salary'), {
      target: { value: '2800' },
    });

    fireEvent.click(screen.getByRole('button', { name: 'hrCommon.save' }));

    expect(mocks.mutate).toHaveBeenCalledWith(
      {
        id: 14,
        body: expect.objectContaining({
          departmentId: '0',
          firstName: 'Nadia',
          lastName: 'Haddad',
          email: 'nadia@example.com',
          role: 'Cafe Lead',
          salary: 2800,
          apps: '["hr"]',
          photoUrl: 'https://example.com/nadia.png',
        }),
      },
      expect.objectContaining({ onSuccess: expect.any(Function) })
    );

    const onSuccess = mocks.mutate.mock.calls[0][1].onSuccess as () => void;
    onSuccess();
    expect(mocks.navigate).toHaveBeenCalledWith({ to: '/hr/staff/14' });
  });

  it('lets an HR Manager edit non-sensitive fields without exposing sensitive inputs', () => {
    mocks.effectiveAccess = createEffectiveAccess('hr', {
      permissions: ['hr:employees:view', 'hr:employees:manage'],
    });

    render(<StaffEdit />);

    expect(screen.queryByLabelText('hrStaff.edit.salary')).not.toBeInTheDocument();
    expect(screen.queryByLabelText('hrCommon.address')).not.toBeInTheDocument();

    fireEvent.change(screen.getByLabelText('hrStaff.edit.role'), {
      target: { value: 'Senior Barista' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'hrCommon.save' }));

    expect(mocks.mutate).toHaveBeenCalledWith(
      {
        id: 14,
        body: expect.objectContaining({
          departmentId: '0',
          role: 'Senior Barista',
          salary: 0,
          address: '',
          notes: '',
        }),
      },
      expect.any(Object)
    );
  });

  it('shows an access message for a plain employee instead of redirecting silently', () => {
    mocks.effectiveAccess = createEffectiveAccess('hr', {
      permissions: ['hr:employees:view'],
    });

    render(
      <HRPermissionGuard permission="hr:employees:manage">
        <StaffEdit />
      </HRPermissionGuard>
    );

    expect(screen.getByText('hrErrors.unauthorized')).toBeInTheDocument();
    expect(screen.queryByLabelText('hrStaff.edit.firstName')).not.toBeInTheDocument();
    expect(mocks.navigate).not.toHaveBeenCalled();
  });

  it('shows not-found state when the staff record returns 404', () => {
    mocks.useStaffRecord.mockReturnValue({
      data: undefined,
      isLoading: false,
      isError: true,
      error: { status: 404 },
      isFetching: false,
      refetch: vi.fn(),
    });

    render(<StaffEdit />);

    expect(screen.getByText('hrStaff.profile.notFoundTitle')).toBeInTheDocument();
  });
});
