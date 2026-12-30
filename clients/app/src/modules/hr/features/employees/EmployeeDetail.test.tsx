import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

const mocks = vi.hoisted(() => ({
  useGetEmployee: vi.fn(),
  useUserStore: vi.fn(),
  effectiveAccess: undefined as unknown,
}));

vi.mock('../../shared/hooks/queries/useEmployees', () => ({
  useGetEmployee: mocks.useGetEmployee,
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

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@tanstack/react-router', () => ({
  useParams: () => ({ id: '42' }),
  useNavigate: () => vi.fn(),
}));

vi.mock('../documents/DocumentVault', () => ({
  default: ({ employeeId }: { employeeId: number }) => <div>vault {employeeId}</div>,
}));

import EmployeeDetail from './EmployeeDetail';

const baseEmployee = {
  id: 42,
  userId: 7,
  jobTitle: 'Line Cook',
  currency: 'USD',
  status: 'active',
  contractType: 'full_time',
  hireDate: '2024-01-01',
  probationEndDate: '2024-04-01',
  monthlySalary: 5000,
  hourlyRate: undefined,
  accountCreationMode: 'invite',
};

describe('EmployeeDetail compensation gating', () => {
  beforeEach(() => {
    mocks.useGetEmployee.mockReset();
    mocks.useUserStore.mockReset();
    mocks.effectiveAccess = createEffectiveAccess('hr', { permissions: ['hr:employees:view'] });
    mocks.useGetEmployee.mockReturnValue({ data: baseEmployee, isLoading: false });
  });

  it('hides salary for a staff-role user', () => {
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

    render(<EmployeeDetail />);
    fireEvent.click(screen.getByText('hrEmployees.employmentInfo'));

    expect(screen.queryByText('hrEmployees.salary')).not.toBeInTheDocument();
    expect(screen.queryByText('5000 USD/mo')).not.toBeInTheDocument();
  });

  it('shows salary for an admin-role user', () => {
    mocks.effectiveAccess = createEffectiveAccess('hr', { isAdmin: true });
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

    render(<EmployeeDetail />);
    fireEvent.click(screen.getByText('hrEmployees.employmentInfo'));

    expect(screen.getByText('hrEmployees.salary')).toBeInTheDocument();
    expect(screen.getByText('5000 USD/mo')).toBeInTheDocument();
  });

  it('shows salary for an owner-role user', () => {
    mocks.effectiveAccess = createEffectiveAccess('hr', { isOwner: true });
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

    render(<EmployeeDetail />);
    fireEvent.click(screen.getByText('hrEmployees.employmentInfo'));

    expect(screen.getByText('hrEmployees.salary')).toBeInTheDocument();
  });
});

describe('EmployeeDetail documents tab', () => {
  const openDocuments = (permissions: string[], userId: number): void => {
    const user = { id: userId, effectiveAccess: createEffectiveAccess('hr', { permissions }) };
    mocks.effectiveAccess = user.effectiveAccess;
    mocks.useGetEmployee.mockReturnValue({ data: baseEmployee, isLoading: false });
    mocks.useUserStore.mockImplementation((selector: (state: { user: typeof user }) => unknown) =>
      selector({ user })
    );
    render(<EmployeeDetail />);
    fireEvent.click(screen.getByText('hrEmployees.documentsTab'));
  };

  it.each([['hr:employees:manage'], ['hr:employees:sensitive_view']])(
    'opens for a holder of %s',
    (permission) => {
      openDocuments(['hr:employees:view', permission], 99);
      expect(screen.getByText('vault 42')).toBeInTheDocument();
    }
  );

  it('opens for the person it is about', () => {
    openDocuments(['hr:employees:view'], 7);
    expect(screen.getByText('vault 42')).toBeInTheDocument();
  });

  it('says no access to a colleague', () => {
    openDocuments(['hr:employees:view'], 99);
    expect(screen.getByText('hrErrors.unauthorized')).toBeInTheDocument();
    expect(screen.queryByText('vault 42')).not.toBeInTheDocument();
  });
});
