import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

const createEntryMutate = vi.hoisted(() => vi.fn());

vi.mock('../../shared/hooks/queries/useTimeEntries', () => ({
  useCreateTimeEntry: () => ({ mutate: createEntryMutate, isPending: false }),
}));

const employeeLookup = vi.hoisted(() => ({
  current: { data: 1, isError: false, error: null } as {
    data: number | undefined;
    isError: boolean;
    error: unknown;
  },
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useMyEmployeeId: () => employeeLookup.current,
}));

import TimeEntryForm from './TimeEntryForm';

interface Prefill {
  durationMinutes?: number;
  description?: string;
  source?: 'manual' | 'timer';
}

const form = (open: boolean, prefill: Prefill): React.JSX.Element => (
  <TimeEntryForm open={open} onClose={() => {}} prefill={prefill} />
);

describe('TimeEntryForm prefill', () => {
  beforeEach(() => {
    createEntryMutate.mockReset();
    employeeLookup.current = { data: 1, isError: false, error: null };
  });

  // The form is mounted while closed, so its state initialisers ran once with
  // the empty prefill. Stopping a timer then opening the modal left the fields
  // empty and the timer's minutes never reached the entry.
  it('seeds duration and description from a prefill that arrives with the open', () => {
    const { rerender } = render(form(false, {}));

    rerender(form(true, { durationMinutes: 90, description: 'Timer work', source: 'timer' }));

    expect(screen.getByLabelText('hrTimeLogging.form.hours')).toHaveValue(1);
    expect(screen.getByLabelText('hrTimeLogging.form.minutes')).toHaveValue(30);
    expect(screen.getByLabelText('hrTimeLogging.form.description')).toHaveValue('Timer work');
  });

  it('submits the full elapsed duration of a multi-day timer', () => {
    render(form(true, { durationMinutes: 3007, description: 'Stock count', source: 'timer' }));
    const hours = screen.getByLabelText('hrTimeLogging.form.hours');
    expect(hours).toHaveValue(50);
    expect(hours).toBeValid();
    fireEvent.click(screen.getByRole('button', { name: 'hrCommon.save' }));
    expect(createEntryMutate).toHaveBeenCalledWith(
      expect.objectContaining({ durationMinutes: 3007, source: 'timer', employeeId: '1' }),
      expect.any(Object)
    );
  });

  it('keeps the single-day limit on manual hours', () => {
    render(form(true, { source: 'manual' }));
    const hours = screen.getByLabelText('hrTimeLogging.form.hours');
    fireEvent.change(hours, { target: { value: '24' } });
    expect(hours).toBeInvalid();
  });

  it('resets the fields on each open so the previous entry does not reappear', () => {
    const timed: Prefill = { durationMinutes: 90, description: 'Timer work', source: 'timer' };
    const { rerender } = render(form(true, timed));

    expect(screen.getByLabelText('hrTimeLogging.form.description')).toHaveValue('Timer work');

    rerender(form(false, timed));
    rerender(form(true, {}));

    expect(screen.getByLabelText('hrTimeLogging.form.hours')).toHaveValue(null);
    expect(screen.getByLabelText('hrTimeLogging.form.minutes')).toHaveValue(null);
    expect(screen.getByLabelText('hrTimeLogging.form.description')).toHaveValue('');
  });
});

describe('TimeEntryForm employee lookup', () => {
  afterEach(() => {
    employeeLookup.current = { data: 1, isError: false, error: null };
  });

  it('says the account has no employee profile when the lookup answers 404', () => {
    employeeLookup.current = { data: undefined, isError: true, error: { status: 404 } };
    render(form(true, {}));

    expect(screen.getByText('hrTimeLogging.noEmployeeProfile')).toBeInTheDocument();
    expect(screen.queryByText('hrTimeLogging.form.employeeLookupFailed')).not.toBeInTheDocument();
  });

  it('keeps the load failure text for other errors', () => {
    employeeLookup.current = { data: undefined, isError: true, error: { status: 500 } };
    render(form(true, {}));

    expect(screen.getByText('hrTimeLogging.form.employeeLookupFailed')).toBeInTheDocument();
  });
});
