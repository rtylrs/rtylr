import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { createInstance } from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import hrCommon from '../../locales/en/hrCommon.json';
import hrLeave from '../../locales/en/hrLeave.json';

const mocks = vi.hoisted(() => ({
  useListLeaveTypes: vi.fn(),
  useListLeaveBalances: vi.fn(),
  useListLeaveRequests: vi.fn(),
  useMyEmployeeId: vi.fn(),
  createMutate: vi.fn(),
  navigate: vi.fn(),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => mocks.navigate,
}));

vi.mock('sonner', () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock('../../shared/hooks/queries/useLeave', () => ({
  useListLeaveTypes: mocks.useListLeaveTypes,
  useListLeaveBalances: mocks.useListLeaveBalances,
  useListLeaveRequests: mocks.useListLeaveRequests,
  useCreateLeaveRequest: () => ({ mutate: mocks.createMutate, isPending: false }),
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useMyEmployeeId: mocks.useMyEmployeeId,
}));

import LeaveRequestForm from './LeaveRequestForm';

async function renderForm() {
  const i18n = createInstance();
  await i18n.init({
    lng: 'en',
    resources: { en: { hrCommon: { hrCommon, hrLeave } } },
  });
  return render(
    <I18nextProvider i18n={i18n}>
      <LeaveRequestForm />
    </I18nextProvider>
  );
}

describe('LeaveRequestForm year-aware balances', () => {
  beforeEach(() => {
    vi.setSystemTime(new Date(2026, 11, 8, 12));
    mocks.useListLeaveTypes.mockReset();
    mocks.useListLeaveBalances.mockReset();
    mocks.useListLeaveRequests.mockReset();
    mocks.useMyEmployeeId.mockReset();
    mocks.createMutate.mockReset();
    mocks.navigate.mockReset();

    mocks.useMyEmployeeId.mockReturnValue({ data: 41 });
    mocks.useListLeaveTypes.mockReturnValue({
      data: [
        { id: '10', name: 'Annual Leave' },
        { id: '11', name: 'Zero Leave' },
      ],
      isLoading: false,
      isError: false,
      refetch: vi.fn(),
    });
    mocks.useListLeaveRequests.mockReturnValue({ data: [] });
    mocks.useListLeaveBalances.mockImplementation((_empId?: string, year?: number) => {
      if (year === 2027) {
        return {
          data: [
            {
              employeeId: '41',
              leaveTypeId: '10',
              year: 2027,
              entitledDays: 15,
              remainingDays: 15,
            },
          ],
        };
      }
      return {
        data: [
          {
            employeeId: '41',
            leaveTypeId: '10',
            year: 2026,
            entitledDays: 15,
            remainingDays: 0,
          },
          {
            employeeId: '41',
            leaveTypeId: '11',
            year: 2026,
            entitledDays: 0,
            // wire omitempty omits zero remaining_days on the wire.
            remainingDays: undefined,
          },
        ],
      };
    });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('fetches next-year balances when start date is in 2027 and submits the request', async () => {
    const { container } = await renderForm();

    fireEvent.change(screen.getByRole('combobox'), { target: { value: '10' } });
    const dateInputs = container.querySelectorAll('input[type="date"]');
    fireEvent.change(dateInputs[0], { target: { value: '2027-01-15' } });
    fireEvent.change(dateInputs[1], { target: { value: '2027-01-15' } });

    expect(mocks.useListLeaveBalances).toHaveBeenLastCalledWith('41', 2027);
    expect(screen.getByText(`15 ${hrLeave.balances.daysLeft}`)).toBeVisible();

    fireEvent.click(screen.getByRole('button', { name: hrLeave.form.submit }));
    expect(mocks.createMutate).toHaveBeenCalledWith(
      {
        employeeId: '41',
        leaveTypeId: '10',
        startDate: '2027-01-15',
        endDate: '2027-01-15',
        totalDays: 1,
        notes: undefined,
      },
      expect.any(Object)
    );
  });

  it('displays 0 days left instead of blank when remainingDays is omitted', async () => {
    await renderForm();

    fireEvent.change(screen.getByRole('combobox'), { target: { value: '11' } });
    expect(screen.getByText(`0 ${hrLeave.balances.daysLeft}`)).toBeVisible();
  });
});
