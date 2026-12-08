import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  useMySchedule: vi.fn(),
  refetch: vi.fn(),
}));

vi.mock('../../shared/hooks/queries/useShifts', () => ({
  useMySchedule: mocks.useMySchedule,
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => key,
    i18n: { language: 'en-US' },
  }),
}));

vi.mock('@voxire/ui', () => ({
  EmptyState: ({
    title,
    description,
    action,
  }: {
    title: string;
    description?: string;
    action?: { label: string; onClick: () => void };
  }) => (
    <div>
      <span>{title}</span>
      {description && <span>{description}</span>}
      {action && (
        <button type="button" onClick={action.onClick}>
          {action.label}
        </button>
      )}
    </div>
  ),
}));

import MySchedule from './MySchedule';
import { canAccessHrPath, getHrNavItems } from '../../navigation';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

describe('MySchedule', () => {
  beforeEach(() => {
    mocks.useMySchedule.mockReset();
    mocks.refetch.mockReset();
  });

  it('renders only the signed-in employee shifts and advances weeks', () => {
    mocks.useMySchedule.mockReturnValue({
      data: {
        weekStart: '2026-12-07',
        shifts: [
          {
            id: 11,
            source: 'shift',
            date: '2026-12-08',
            startTime: '09:00',
            endTime: '17:00',
            status: 'scheduled',
            name: 'Morning',
            published: true,
          },
        ],
      },
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: mocks.refetch,
    });

    render(<MySchedule />);

    expect(screen.getByText('Morning')).toBeInTheDocument();
    expect(screen.getByText('09:00 - 17:00')).toBeInTheDocument();
    expect(screen.getByText('hrShifts.statuses.scheduled')).toBeInTheDocument();

    const initialWeek = mocks.useMySchedule.mock.calls[0][0] as string;
    fireEvent.click(screen.getByRole('button', { name: 'hrShifts.nextWeek' }));
    const nextWeek = mocks.useMySchedule.mock.calls[1][0] as string;
    expect(nextWeek).not.toBe(initialWeek);
  });

  it('renders the empty state when no shifts are scheduled', () => {
    mocks.useMySchedule.mockReturnValue({
      data: { weekStart: '2026-12-07', shifts: [] },
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: mocks.refetch,
    });

    render(<MySchedule />);

    expect(screen.getByText('hrShifts.mySchedule.emptyTitle')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'hrCommon.refresh' }));
    expect(mocks.refetch).toHaveBeenCalledOnce();
  });

  it('exposes My Schedule and My Pay Slips in HR nav even without payroll config or management permissions', () => {
    const items = getHrNavItems(null);
    const paths = items.map((item) => item.path);
    expect(paths).toContain('/hr/my-schedule');
    expect(paths).toContain('/hr/payroll/my-payslips');
    expect(paths).not.toContain('/hr/payroll');

    const employee = {
      effectiveAccess: createEffectiveAccess('hr', { permissions: [] }),
    } as Parameters<typeof canAccessHrPath>[0];

    expect(canAccessHrPath(employee, '/hr/my-schedule')).toBe(true);
    expect(canAccessHrPath(employee, '/hr/schedule')).toBe(true);
    expect(canAccessHrPath(employee, '/hr/shifts/roster')).toBe(true);
    expect(canAccessHrPath(employee, '/hr/payroll/my-payslips')).toBe(true);
    expect(canAccessHrPath(employee, '/hr/payroll/payslips')).toBe(true);
    expect(canAccessHrPath(employee, '/hr/payslips')).toBe(true);
    // Management payroll remains blocked for regular employees.
    expect(canAccessHrPath(employee, '/hr/payroll')).toBe(false);
    expect(canAccessHrPath(employee, '/hr/shifts')).toBe(false);
  });
});
