import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import enAttendance from '../../locales/en/hrAttendance.json';
import enCommon from '../../locales/en/hrCommon.json';
import enErrors from '../../locales/en/hrErrors.json';
import enSetup from '../../locales/en/hrSetup.json';

const translations: Record<string, unknown> = {
  hrAttendance: enAttendance,
  hrCommon: enCommon,
  hrErrors: enErrors,
  hrSetup: enSetup,
};

function lookup(key: string, values?: Record<string, unknown>): string {
  const parts = key.split('.');
  let current: unknown = translations;
  for (const part of parts) {
    if (!current || typeof current !== 'object' || !(part in current)) return key;
    current = (current as Record<string, unknown>)[part];
  }
  if (typeof current !== 'string') return key;
  return current.replace(/\{\{(\w+)\}\}/g, (_, name: string) => String(values?.[name] ?? ''));
}

const mocks = vi.hoisted(() => ({
  clockInMutate: vi.fn(),
  clockOutMutate: vi.fn(),
  setPinMutate: vi.fn(),
  refetchLocations: vi.fn(),
  i18n: { language: 'en' },
  breaks: [] as Array<{
    id: number;
    employeeId?: number;
    staffId: number;
    staffName: string;
    start: string;
    end?: string;
    type: 'Lunch' | 'Short' | 'Other';
  }>,
  locationsState: {
    data: [] as Array<{ id: string; name: string; isDefault: boolean }>,
    isPending: false,
    isError: false,
    isFetching: false,
  },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: lookup, i18n: mocks.i18n }),
}));

vi.mock('../../shared/hooks/queries/useAttendance', () => ({
  useAttendanceLocations: () => ({
    ...mocks.locationsState,
    refetch: mocks.refetchLocations,
  }),
  useClockIn: () => ({ mutate: mocks.clockInMutate, isPending: false }),
  useClockOut: () => ({ mutate: mocks.clockOutMutate, isPending: false }),
  useSetPin: () => ({ mutate: mocks.setPinMutate, isPending: false }),
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useBreaks: () => ({ data: mocks.breaks }),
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

import ClockInWidget from './ClockInWidget';

describe('ClockInWidget', () => {
  beforeEach(() => {
    mocks.clockInMutate.mockReset();
    mocks.clockOutMutate.mockReset();
    mocks.setPinMutate.mockReset();
    mocks.refetchLocations.mockReset();
    mocks.breaks = [];
    mocks.i18n.language = 'en';
    mocks.locationsState = {
      data: [],
      isPending: false,
      isError: false,
      isFetching: false,
    };
  });

  it('allows app clock-in even when the business has no HR locations configured', () => {
    render(<ClockInWidget />);

    const button = screen.getByRole('button', { name: enAttendance.clockWidget.clockInApp });
    expect(button).toBeEnabled();

    fireEvent.click(button);
    expect(mocks.clockInMutate).toHaveBeenCalledWith({ method: 'app', locationId: undefined });
  });

  it('sends the default HR location when one exists', () => {
    mocks.locationsState.data = [
      { id: '2', name: 'Secondary', isDefault: false },
      { id: '5', name: 'Main Cafe', isDefault: true },
    ];

    render(<ClockInWidget />);

    const button = screen.getByRole('button', { name: enAttendance.clockWidget.clockInApp });
    expect(button).toBeEnabled();

    fireEvent.click(button);
    expect(mocks.clockInMutate).toHaveBeenCalledWith({ method: 'app', locationId: '5' });
  });

  it('explains why clock-in is unavailable while work locations are loading', () => {
    mocks.locationsState.isPending = true;

    render(<ClockInWidget />);

    expect(
      screen.getByRole('button', { name: enAttendance.clockWidget.clockInApp })
    ).toBeDisabled();
    expect(screen.getByRole('status')).toBeInTheDocument();
  });

  it('explains location load failure and offers a retry button', () => {
    mocks.locationsState.isError = true;

    render(<ClockInWidget />);

    expect(
      screen.getByRole('button', { name: enAttendance.clockWidget.clockInApp })
    ).toBeDisabled();
    expect(screen.getByRole('alert')).toHaveTextContent(
      enAttendance.clockWidget.locationsLoadFailed
    );
    fireEvent.click(screen.getByRole('button', { name: enCommon.retry }));
    expect(mocks.refetchLocations).toHaveBeenCalledTimes(1);
  });

  it('explains why clock-in is disabled when the user has no linked employee profile', () => {
    mocks.locationsState.data = [{ id: '5', name: 'Main Cafe', isDefault: true }];

    render(<ClockInWidget employeeProfileMissing />);

    expect(
      screen.getByRole('button', { name: enAttendance.clockWidget.clockInApp })
    ).toBeDisabled();
    expect(screen.getByRole('alert')).toHaveTextContent(enAttendance.clockWidget.noEmployeeProfile);
  });

  describe('status line while clocked in', () => {
    const clockInAt = Date.UTC(2026, 11, 24, 8, 0) / 1000;
    const breakStart = '2026-12-24T12:30:00Z';
    const shown = (date: Date, language = 'en'): string =>
      date.toLocaleTimeString(language, { hour: '2-digit', minute: '2-digit' });
    const record = {
      id: '41',
      employeeId: '9',
      clockInAt: String(clockInAt),
    } as React.ComponentProps<typeof ClockInWidget>['activeRecord'];

    it('sends the active shift id when clocking out during a break', () => {
      mocks.breaks = [
        { id: 3, employeeId: 9, staffId: 0, staffName: 'Jad', start: breakStart, type: 'Lunch' },
      ];
      render(<ClockInWidget activeRecord={record} />);
      fireEvent.click(screen.getByRole('button', { name: enAttendance.clockWidget.clockOutBtn }));
      expect(mocks.clockOutMutate).toHaveBeenCalledWith({ attendanceRecordId: '41' });
    });

    it('shows the clock in time while working', () => {
      render(<ClockInWidget activeRecord={record} />);

      expect(
        screen.getByText(`Since ${shown(new Date(clockInAt * 1000))}`, { exact: false })
      ).toBeInTheDocument();
    });

    // T-1195: on a break the line still showed the clock in time.
    it('shows when the open break started while on a break', () => {
      mocks.breaks = [
        { id: 3, employeeId: 9, staffId: 0, staffName: 'Jad', start: breakStart, type: 'Lunch' },
      ];

      render(<ClockInWidget activeRecord={record} />);

      expect(
        screen.getByText(`On break since ${shown(new Date(breakStart))}`, { exact: false })
      ).toBeInTheDocument();
      expect(
        screen.queryByText(`Since ${shown(new Date(clockInAt * 1000))}`, { exact: false })
      ).not.toBeInTheDocument();
    });

    it('formats the break start in the app language, not the browser one', () => {
      mocks.i18n.language = 'ar';
      mocks.breaks = [
        { id: 3, employeeId: 9, staffId: 0, staffName: 'Jad', start: breakStart, type: 'Lunch' },
      ];

      render(<ClockInWidget activeRecord={record} />);

      const arabic = shown(new Date(breakStart), 'ar');
      expect(arabic).not.toBe(shown(new Date(breakStart)));
      expect(screen.getByText(`On break since ${arabic}`, { exact: false })).toBeInTheDocument();
    });

    // Managers list everyone's breaks: another employee's open break is not ours.
    it("ignores another employee's open break", () => {
      mocks.breaks = [
        { id: 4, employeeId: 10, staffId: 0, staffName: 'Omar', start: breakStart, type: 'Lunch' },
      ];

      render(<ClockInWidget activeRecord={record} />);

      expect(
        screen.getByText(`Since ${shown(new Date(clockInAt * 1000))}`, { exact: false })
      ).toBeInTheDocument();
      expect(screen.queryByText(/On break since/)).not.toBeInTheDocument();
    });

    it('puts the late badge on the inline start side, so it follows right to left', () => {
      render(
        <ClockInWidget
          activeRecord={{ ...record, isLate: true, lateMinutes: 12 } as typeof record}
        />
      );

      const badge = screen.getByText(/12/);
      expect(badge.style.marginInlineStart).toBe('8px');
      expect(badge.style.marginLeft).toBe('');
    });

    it('ignores a finished break', () => {
      mocks.breaks = [
        {
          id: 3,
          employeeId: 9,
          staffId: 0,
          staffName: 'Jad',
          start: breakStart,
          end: '2026-12-24T12:45:00Z',
          type: 'Lunch',
        },
      ];

      render(<ClockInWidget activeRecord={record} />);

      expect(
        screen.getByText(`Since ${shown(new Date(clockInAt * 1000))}`, { exact: false })
      ).toBeInTheDocument();
    });
  });
});
