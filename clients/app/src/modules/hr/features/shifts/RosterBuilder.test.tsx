import path from 'node:path';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';

const mocks = vi.hoisted(() => ({
  roster: vi.fn(),
  setOutcome: vi.fn(),
  assign: vi.fn(),
  shifts: vi.fn(),
}));

vi.mock('../../shared/hooks/queries/useShifts', () => ({
  useGetRoster: () => ({ data: mocks.roster(), isLoading: false, refetch: vi.fn() }),
  useListShifts: () => ({ data: mocks.shifts() }),
  useCreateShiftAssignment: () => ({ mutate: mocks.assign, isPending: false }),
  usePublishRoster: () => ({ mutate: vi.fn(), isPending: false }),
  useSetShiftOutcome: () => ({ mutate: mocks.setOutcome, isPending: false }),
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-virtual', () => ({
  useVirtualizer: ({ count }: { count: number }) => ({
    getTotalSize: () => count * 56,
    getVirtualItems: () =>
      Array.from({ length: count }, (_, index) => ({ index, start: index * 56, size: 56 })),
  }),
}));

import { toLocalIso } from '../../shared/lib/dateUtils';
import RosterBuilder from './RosterBuilder';

beforeAll(() => initTestI18nFrom(path.resolve(__dirname, '../../locales')));
beforeEach(() => {
  vi.clearAllMocks();
  const shift = { shiftId: 1, shiftName: 'Morning', startTime: '09:00', endTime: '17:00' };
  mocks.shifts.mockReturnValue([]);
  mocks.roster.mockReturnValue([
    {
      staffId: 4,
      staffName: 'Rana Haddad',
      assignments: [
        { ...shift, id: 41, date: toLocalIso(new Date()), color: '', status: 'no_show' },
      ],
    },
  ]);
});

describe('shift outcomes on the roster', () => {
  it('shows a no-show and lets a manager mark the shift completed', () => {
    render(<RosterBuilder />);
    fireEvent.click(screen.getByRole('button', { name: /09:00–17:00/ }));

    const outcome = screen.getByRole('combobox');
    expect(outcome).toHaveValue('no_show');
    expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled();
    fireEvent.change(outcome, { target: { value: 'completed' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(mocks.setOutcome.mock.calls[0][0]).toEqual({ id: 41, status: 'completed' });
    expect(screen.queryByText('Shift Template')).not.toBeInTheDocument();
  });

  it('labels only the shifts that have an outcome', () => {
    const [row] = mocks.roster();
    mocks.roster.mockReturnValue([
      { ...row, assignments: [{ ...row.assignments[0], status: 'scheduled' }] },
    ]);
    render(<RosterBuilder />);
    expect(screen.getByRole('button', { name: /09:00–17:00/ })).toHaveTextContent(/^09:00–17:00$/);
  });
});

it('shows hours and minutes, without the seconds the server sends', () => {
  const times = { startTime: '09:00:00', endTime: '17:00:00' };
  const [row] = mocks.roster();
  mocks.roster.mockReturnValue([{ ...row, assignments: [{ ...row.assignments[0], ...times }] }]);
  mocks.shifts.mockReturnValue([{ id: 1, name: 'Morning', ...times }]);
  render(<RosterBuilder />);

  fireEvent.click(screen.getByRole('button', { name: /09:00–17:00/ }));
  expect(screen.getByText(/· 09:00–17:00$/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

  fireEvent.click(screen.getAllByRole('button', { name: 'Assign Shift' })[0]);
  expect(screen.getByRole('option', { name: '09:00 – 17:00 (Morning)' })).toBeInTheDocument();
});
