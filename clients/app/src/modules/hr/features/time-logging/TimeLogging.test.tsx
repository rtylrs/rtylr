import React from 'react';
import { render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('./ActiveTimer', () => ({ default: () => <div>active timer</div> }));
vi.mock('./TimeEntryForm', () => ({ default: () => null }));

vi.mock('../../shared/hooks/queries/useTimeEntries', () => ({
  useListTimeEntries: () => ({ data: undefined, isLoading: false }),
  useDeleteTimeEntry: () => ({ mutate: vi.fn() }),
}));

const employeeLookup = vi.hoisted(() => ({
  current: { data: undefined, isError: false, error: null, refetch: () => {} } as {
    data: number | undefined;
    isError: boolean;
    error: unknown;
    refetch: () => void;
  },
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useMyEmployeeId: () => employeeLookup.current,
}));

import TimeLogging from './TimeLogging';

const lookupFails = (status: number): void => {
  employeeLookup.current = {
    data: undefined,
    isError: true,
    error: { status },
    refetch: () => {},
  };
};

describe('TimeLogging employee lookup', () => {
  beforeEach(() => {
    employeeLookup.current = { data: undefined, isError: false, error: null, refetch: () => {} };
  });

  // T-1329: a person with no employee record was told they had no access.
  it('says the account has no employee profile when the lookup answers 404', () => {
    lookupFails(404);
    render(<TimeLogging />);

    expect(screen.getByText('hrAttendance.noEmployeeProfileTitle')).toBeInTheDocument();
    expect(screen.getByText('hrTimeLogging.noEmployeeProfile')).toBeInTheDocument();
    expect(screen.queryByText('hrErrors.unauthorized')).not.toBeInTheDocument();
    expect(screen.queryByText('hrCommon.retry')).not.toBeInTheDocument();
  });

  // Nothing can be saved without a profile, so a timer run now would be lost.
  it('offers no timer or new entry without an employee profile', () => {
    lookupFails(404);
    render(<TimeLogging />);

    expect(screen.queryByText('active timer')).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'hrTimeLogging.addEntry' })
    ).not.toBeInTheDocument();
  });

  it('keeps the timer and new entry when the lookup can be retried', () => {
    lookupFails(500);
    render(<TimeLogging />);

    expect(screen.getByText('active timer')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'hrTimeLogging.addEntry' })).toBeInTheDocument();
  });

  it('still says access is missing when the lookup answers 403', () => {
    lookupFails(403);
    render(<TimeLogging />);

    expect(screen.getByText('hrTimeLogging.employeeLookupFailed')).toBeInTheDocument();
    expect(screen.getByText('hrErrors.unauthorized')).toBeInTheDocument();
    expect(screen.getByText('hrCommon.retry')).toBeInTheDocument();
  });

  it('offers a retry without blaming access when the lookup fails otherwise', () => {
    lookupFails(500);
    render(<TimeLogging />);

    expect(screen.getByText('hrTimeLogging.employeeLookupFailed')).toBeInTheDocument();
    expect(screen.getByText('hrErrors.generic')).toBeInTheDocument();
    expect(screen.queryByText('hrErrors.unauthorized')).not.toBeInTheDocument();
    expect(screen.getByText('hrCommon.retry')).toBeInTheDocument();
  });
});
