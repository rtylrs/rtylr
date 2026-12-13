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
  clockInMutate: vi.fn(),
  clockOutMutate: vi.fn(),
  setPinMutate: vi.fn(),
  refetchLocations: vi.fn(),
  locationsState: {
    data: [] as Array<{ id: string; name: string; isDefault: boolean }>,
    isPending: false,
    isError: false,
    isFetching: false,
  },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: lookup }),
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

import ClockInWidget from './ClockInWidget';

describe('ClockInWidget', () => {
  beforeEach(() => {
    mocks.clockInMutate.mockReset();
    mocks.clockOutMutate.mockReset();
    mocks.setPinMutate.mockReset();
    mocks.refetchLocations.mockReset();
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
});
