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
  useTranslation: () => ({ t: lookup }),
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
  useBreaks: () => ({ data: [] }),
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
    mocks.attendanceState = {
      data: { records: [] },
      isPending: false,
      isError: false,
      error: null,
      isFetching: false,
      refetch: vi.fn(),
    };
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
