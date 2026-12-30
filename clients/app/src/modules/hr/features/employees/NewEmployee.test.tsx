import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import NewEmployee from './NewEmployee';

const mocks = vi.hoisted(() => ({
  mutate: vi.fn(),
  team: vi.fn(),
  canReadTeam: true,
  departments: [{ id: 7, name: 'Kitchen' }],
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({ useNavigate: () => vi.fn() }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }));
vi.mock('../../../../shared/stores/userStore', () => ({ useUserStore: () => mocks.canReadTeam }));
vi.mock('../../../../shared/hooks/queries/useTeam', () => ({ useTeam: mocks.team }));
vi.mock('../../shared/hooks/queries/useAttendance', () => ({
  useAttendanceLocations: () => ({ data: [{ id: '12', name: 'Main Street' }] }),
}));
vi.mock('../../shared/hooks/queries/useEmployees', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../shared/hooks/queries/useEmployees')>()),
  useListEmployees: () => ({ data: { employees: [{ userId: '3' }] } }),
  useCreateEmployee: () => ({ mutate: mocks.mutate }),
}));
vi.mock('../departments/useDepartments', () => ({
  useDepartments: () => ({ data: mocks.departments }),
}));
vi.mock('../departments/CreateDepartmentForm', () => ({
  default: ({ open }: { open: boolean }) => (open ? <div role="dialog">Department</div> : null),
}));
vi.mock('./CreateLocationForm', () => ({ default: () => null }));

describe('New employee choices', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.canReadTeam = true;
    mocks.departments = [{ id: 7, name: 'Kitchen' }];
    mocks.team.mockReturnValue({
      data: {
        members: [
          { id: '3', isActive: true, email: 'linked@example.com' },
          { id: '4', isActive: true, email: 'lee@example.com', fullName: 'Lee Chen' },
          { id: '5', isActive: false, email: 'inactive@example.com' },
        ],
      },
    });
  });

  it('submits the selected member, location and department IDs', () => {
    render(<NewEmployee />);
    expect(screen.getByRole('option', { name: 'linked@example.com' })).toBeDisabled();
    expect(screen.queryByText('inactive@example.com')).toBeNull();
    expect(screen.getByRole('option', { name: 'Main Street' })).toHaveValue('12');
    for (const [field, value] of Object.entries({
      firstName: 'Lee',
      lastName: 'Chen',
      email: 'lee@example.com',
      jobTitle: 'Cook',
      teamMember: '4',
      departmentId: '7',
      locationId: '12',
    }))
      fireEvent.change(screen.getByLabelText(`hrEmployees.form.${field}`), { target: { value } });
    fireEvent.click(screen.getByRole('button', { name: 'hrEmployees.form.submit' }));
    expect(mocks.mutate).toHaveBeenCalledWith(
      expect.objectContaining({ userId: 4, departmentId: 7, locationId: 12 }),
      expect.any(Object)
    );
  });

  const fillPerson = (): void => {
    for (const [field, value] of Object.entries({
      firstName: 'Lee',
      lastName: 'Chen',
      email: 'lee@example.com',
      jobTitle: 'Cook',
      departmentId: '7',
      locationId: '12',
    }))
      fireEvent.change(screen.getByLabelText(`hrEmployees.form.${field}`), { target: { value } });
  };
  const typePay = (field: string, value: string): void => {
    fireEvent.change(screen.getByLabelText(`hrEmployees.form.${field}`), { target: { value } });
  };
  const submit = (): void => {
    fireEvent.click(screen.getByRole('button', { name: 'hrEmployees.form.submit' }));
  };

  it('reads pay with a decimal comma, and leaves out what was not given', () => {
    render(<NewEmployee />);
    fillPerson();
    typePay('monthlySalary', '1250,50');
    typePay('hourlyRate', '9');
    typePay('hourlyRate', '');
    submit();
    expect(mocks.mutate.mock.calls[0]?.[0]).toMatchObject({ salary: 1250.5 });
    expect(mocks.mutate.mock.calls[0]?.[0].hourlyRate).toBeUndefined();
  });

  it('refuses pay it cannot read, and keeps it as typed', () => {
    render(<NewEmployee />);
    fillPerson();
    typePay('hourlyRate', '1.500');
    submit();
    const rate = screen.getByLabelText('hrEmployees.form.hourlyRate');
    expect(mocks.mutate).not.toHaveBeenCalled();
    expect(rate).toHaveFocus();
    expect(rate).toHaveValue('1.500');
    expect(rate).toHaveAccessibleDescription('common.typedNumber.twoDecimals');

    typePay('hourlyRate', '15');
    expect(rate).not.toBeInvalid();
    submit();
    expect(mocks.mutate).toHaveBeenCalledTimes(1);
  });

  it('opens department creation without querying the team for an HR-only manager', () => {
    mocks.canReadTeam = false;
    mocks.departments = [];
    render(<NewEmployee />);
    expect(mocks.team).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'hrDepartments.addNew' }));
    expect(screen.getByRole('dialog')).toBeInTheDocument();
  });
});
