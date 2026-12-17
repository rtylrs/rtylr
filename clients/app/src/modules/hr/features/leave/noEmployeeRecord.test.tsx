import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18n } from '../../shared/testing/i18n';

const mocks = vi.hoisted(() => ({
  employee: {} as Record<string, unknown>,
  refetchEmployee: vi.fn(),
  refetchBalances: vi.fn(),
  navigate: vi.fn(),
}));

vi.mock('@tanstack/react-router', () => ({ useNavigate: () => mocks.navigate }));
vi.mock('../../shared/hooks/queries/useLeave', () => ({
  useListLeaveTypes: () => ({ data: [{ id: '10', name: 'Annual Leave' }] }),
  useListLeaveBalances: () => ({ data: undefined, refetch: mocks.refetchBalances }),
  useListLeaveRequests: () => ({ data: [] }),
  useCreateLeaveRequest: () => ({ mutate: vi.fn(), isPending: false }),
}));
vi.mock('../../shared/hooks/useHrExtras', () => ({
  useMyEmployeeId: () => ({ refetch: mocks.refetchEmployee, ...mocks.employee }),
}));

import LeaveBalances from './LeaveBalances';
import LeaveRequestForm from './LeaveRequestForm';

beforeAll(() => initTestI18n('en'));
beforeEach(() => vi.clearAllMocks());

describe('leave for an account without an employee record', () => {
  it('says so on My Leave and offers no refresh, which would load everybody', () => {
    mocks.employee = { error: { statusCode: 404 } };
    render(<LeaveBalances />);
    expect(screen.getByText('No employee profile linked')).toBeInTheDocument();
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('still offers a retry when the employee record failed to load', async () => {
    mocks.employee = { error: { statusCode: 503 } };
    render(<LeaveBalances />);
    expect(screen.queryByText('No employee profile linked')).toBeNull();
    await userEvent.click(screen.getByRole('button'));
    expect(mocks.refetchEmployee).toHaveBeenCalledOnce();
    expect(mocks.refetchBalances).not.toHaveBeenCalled();
  });

  it('says why Submit is off', () => {
    mocks.employee = { error: { statusCode: 404 } };
    render(<LeaveRequestForm />);
    const submit = screen.getByRole('button', { name: 'Submit Request' });
    expect(submit).toBeDisabled();
    expect(submit).toHaveAccessibleDescription(/not linked to an employee profile/);
  });

  it('gives no reason while the employee record is there', () => {
    mocks.employee = { data: 41 };
    render(<LeaveRequestForm />);
    expect(screen.getByRole('button', { name: 'Submit Request' })).toBeEnabled();
    expect(screen.queryByRole('alert')).toBeNull();
  });
});
