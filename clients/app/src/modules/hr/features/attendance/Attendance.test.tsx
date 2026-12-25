import React from 'react';
import { render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import enAttendance from '../../locales/en/hrAttendance.json';
import enCommon from '../../locales/en/hrCommon.json';
import enErrors from '../../locales/en/hrErrors.json';
import enNav from '../../locales/en/hrNav.json';

const translations: Record<string, unknown> = {
  hrAttendance: enAttendance,
  hrCommon: enCommon,
  hrErrors: enErrors,
  hrNav: enNav,
};

function lookup(key: string): string {
  const parts = key.split('.');
  let current: unknown = translations;
  for (const part of parts) {
    if (!current || typeof current !== 'object' || !(part in current)) return key;
    current = (current as Record<string, unknown>)[part];
  }
  return typeof current === 'string' ? current : key;
}

const mocks = vi.hoisted(() => ({
  fullPage: false,
  attendanceState: {
    data: undefined as { records?: Array<Record<string, unknown>> } | undefined,
    isPending: false,
    isError: false,
    error: null as unknown,
    isFetching: false,
    refetch: vi.fn(),
  },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: lookup, i18n: { language: 'en' } }),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('../../shared/hooks/queries/useAttendance', () => ({
  useGetMyAttendance: () => mocks.attendanceState,
  useAttendanceLocations: () => ({
    data: [],
    isPending: false,
    isError: false,
    isFetching: false,
    refetch: vi.fn(),
  }),
  useClockIn: () => ({ mutate: vi.fn(), isPending: false }),
  useClockOut: () => ({ mutate: vi.fn(), isPending: false }),
  useSetPin: () => ({ mutate: vi.fn(), isPending: false }),
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useBreaks: () => ({
    data: [
      ...Array.from({ length: mocks.fullPage ? 97 : 0 }, (_, i) => ({
        id: 10 + i,
        employeeId: 10,
        start: '2026-12-25T10:00:00Z',
      })),
      {
        id: 1,
        employeeId: 9,
        start: '2026-12-24T11:12:00Z',
        end: '2026-12-24T11:14:00Z',
        durationMin: 0,
      },
      { id: 2, employeeId: 10, start: '2026-12-24T11:12:00Z', end: '2026-12-24T11:15:00Z' },
      { id: 3, employeeId: 9, start: '2026-12-23T11:12:00Z', end: '2026-12-23T11:16:00Z' },
    ],
  }),
  useStartBreak: () => ({ mutate: vi.fn(), isPending: false }),
  useEndBreak: () => ({ mutate: vi.fn(), isPending: false }),
}));

vi.mock('../../shared/stores/hrConfigStore', () => ({
  useHRConfigStore: (selector: (s: { config: { clockInMethods?: string[] } | null }) => unknown) =>
    selector({ config: { clockInMethods: ['app'] } }),
}));

vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: (selector: (s: { user: { id: string } | null }) => unknown) =>
    selector({ user: { id: '7' } }),
}));

import Attendance from './Attendance';

describe('Attendance page', () => {
  beforeEach(() => {
    mocks.fullPage = false;
    mocks.attendanceState = {
      data: { records: [] },
      isPending: false,
      isError: false,
      error: null,
      isFetching: false,
      refetch: vi.fn(),
    };
  });

  it('shows only this employee’s session breaks and uses elapsed timestamps for both durations', () => {
    mocks.attendanceState.data = {
      records: [
        {
          id: '1',
          employeeId: '9',
          clockInAt: String(Date.parse('2026-12-24T11:11:00Z') / 1000),
          clockOutAt: String(Date.parse('2026-12-24T11:19:00Z') / 1000),
          durationMinutes: 7207,
          clockInMethod: 'app',
          status: 'present',
        },
      ],
    };
    render(<Attendance />);
    expect(screen.getByText('8 min')).toBeInTheDocument();
    expect(screen.getByText(/\(2 min\)/)).toBeInTheDocument();
    expect(screen.queryByText(/\([34] min\)/)).not.toBeInTheDocument();
  });

  it('keeps the compact duration of a full shift even with a stale total', () => {
    mocks.attendanceState.data = {
      records: [
        {
          id: '9401',
          employeeId: '9',
          clockInAt: String(Date.parse('2026-12-24T07:02:00Z') / 1000),
          clockOutAt: String(Date.parse('2026-12-24T15:10:00Z') / 1000),
          durationMinutes: 7207,
          clockInMethod: 'app',
          status: 'present',
        },
      ],
    };
    render(<Attendance />);
    expect(screen.getByText('8h 8m')).toBeInTheDocument();
  });

  it('flags older and boundary shifts when a full team page may omit breaks', () => {
    mocks.fullPage = true;
    mocks.attendanceState.data = {
      records: [22, 23, 24].map((day) => ({
        id: String(day),
        employeeId: '9',
        clockInAt: String(Date.UTC(2026, 11, day, 11, 12) / 1000),
        clockOutAt: String(Date.UTC(2026, 11, day, 11, 19) / 1000),
        clockInMethod: 'app',
        status: 'present',
      })),
    };
    render(<Attendance />);
    expect(screen.getAllByText(enAttendance.incompleteBreaks)).toHaveLength(2);
    expect(screen.getByText(/\(4 min\)/)).toBeInTheDocument();
  });

  it('shows a clear message and disables clock-in when the account has no HR employee profile', () => {
    mocks.attendanceState = {
      data: undefined,
      isPending: false,
      isError: true,
      error: { statusCode: 404, message: 'No employee record is linked to this account' },
      isFetching: false,
      refetch: vi.fn(),
    };

    render(<Attendance />);

    expect(
      screen.getByRole('button', { name: enAttendance.clockWidget.clockInApp })
    ).toBeDisabled();
    expect(screen.getByRole('alert')).toHaveTextContent(enAttendance.clockWidget.noEmployeeProfile);
    expect(screen.getByText(enAttendance.noEmployeeProfileTitle)).toBeInTheDocument();
  });

  it('enables clock-in when the user has an employee profile even without HR locations', () => {
    render(<Attendance />);

    expect(screen.getByRole('button', { name: enAttendance.clockWidget.clockInApp })).toBeEnabled();
    expect(screen.getByText(enAttendance.emptyTitle)).toBeInTheDocument();
  });
});
