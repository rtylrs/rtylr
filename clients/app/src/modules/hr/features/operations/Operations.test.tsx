import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

const mocks = vi.hoisted(() => ({
  useUserStore: vi.fn(),
  effectiveAccess: undefined as unknown,
  useSwaps: vi.fn(),
  createSwapMutate: vi.fn(),
  resolveSwapMutate: vi.fn(),
  useBreaks: vi.fn(),
  startBreakMutate: vi.fn(),
  endBreakMutate: vi.fn(),
  useOvertimeAlerts: vi.fn(),
  useHrSettings: vi.fn(),
  useAvailability: vi.fn(),
  usePayroll: vi.fn(),
  useStaff: vi.fn(),
  refetchSwaps: vi.fn(),
  refetchAvailability: vi.fn(),
  refetchOvertimeAlerts: vi.fn(),
}));

vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: Object.assign(mocks.useUserStore, {
    getState: () => ({
      user: { effectiveAccess: mocks.effectiveAccess },
      effectiveAccess: mocks.effectiveAccess,
    }),
  }),
}));

vi.mock('sonner', () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }),
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useSwaps: mocks.useSwaps,
  useCreateSwap: () => ({ mutate: mocks.createSwapMutate }),
  useResolveSwap: () => ({ mutate: mocks.resolveSwapMutate }),
  useBreaks: mocks.useBreaks,
  useStartBreak: () => ({ mutate: mocks.startBreakMutate }),
  useEndBreak: () => ({ mutate: mocks.endBreakMutate }),
  useOvertimeAlerts: mocks.useOvertimeAlerts,
  useHrSettings: mocks.useHrSettings,
}));

vi.mock('../../shared/hooks/queries/useAvailability', () => ({
  useAvailability: mocks.useAvailability,
}));

vi.mock('../payroll/usePayroll', () => ({
  usePayroll: mocks.usePayroll,
}));

vi.mock('../staff/useStaff', () => ({
  useStaff: mocks.useStaff,
}));

import Operations from './Operations';
import { formatCurrency } from '../../shared/lib/hrNumberUtils';

function setAccess(effectiveAccess: ReturnType<typeof createEffectiveAccess>): void {
  mocks.effectiveAccess = effectiveAccess;
  mocks.useUserStore.mockImplementation(
    (
      selector: (state: { user: { effectiveAccess: unknown }; effectiveAccess: unknown }) => unknown
    ) => selector({ user: { effectiveAccess }, effectiveAccess })
  );
}

describe('Operations empty states', () => {
  beforeEach(() => {
    Object.values(mocks).forEach((m) => {
      if (typeof m === 'function' && 'mockReset' in m && typeof m.mockReset === 'function')
        m.mockReset();
    });

    setAccess(createEffectiveAccess('hr', { isOwner: true }));
    mocks.useStaff.mockReturnValue({ data: [] });
    mocks.usePayroll.mockReturnValue({ data: [] });
    mocks.useSwaps.mockReturnValue({ data: [], refetch: mocks.refetchSwaps });
    mocks.useBreaks.mockReturnValue({ data: [] });
    mocks.useOvertimeAlerts.mockReturnValue({ data: [], refetch: mocks.refetchOvertimeAlerts });
    mocks.useHrSettings.mockReturnValue({ data: { currency: 'USD' } });
    mocks.useAvailability.mockReturnValue({ data: [], refetch: mocks.refetchAvailability });
  });

  it('shows the swaps empty state and refetches on CTA click (Swap Shifts tab)', () => {
    render(<Operations />);

    fireEvent.click(screen.getByRole('button', { name: 'Swap Shifts' }));

    expect(screen.getByText('hrOperations.emptySwapsTitle')).toBeInTheDocument();
    expect(screen.getByText('hrOperations.emptySwapsDescription')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'hrCommon.refresh' }));

    expect(mocks.refetchSwaps).toHaveBeenCalledOnce();
  });

  it('shows the availability empty state and refetches on CTA click', () => {
    render(<Operations />);

    fireEvent.click(screen.getByRole('button', { name: 'Availability' }));

    expect(screen.getByText('hrOperations.availability.emptyTitle')).toBeInTheDocument();
    expect(screen.getByText('hrOperations.availability.emptyDescription')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'hrCommon.refresh' }));

    expect(mocks.refetchAvailability).toHaveBeenCalledOnce();
  });

  it('starts the lunch break of the person signed in, not the first staff row', () => {
    mocks.useStaff.mockReturnValue({
      data: [{ id: 9, name: 'Someone Else', department: 'Bar' }],
    });
    render(<Operations />);

    fireEvent.click(screen.getByRole('button', { name: 'Breaks' }));

    expect(screen.getByText('hrOperations.emptyBreaksTitle')).toBeInTheDocument();
    expect(screen.getByText('hrOperations.emptyBreaksDescription')).toBeInTheDocument();

    fireEvent.click(screen.getAllByRole('button', { name: 'hrOperations.startLunchBreak' })[0]);

    expect(mocks.startBreakMutate).toHaveBeenCalledOnce();
    expect(mocks.startBreakMutate.mock.calls[0][0]).toEqual({ type: 'Lunch' });
  });

  it('shows a running break as in progress with its translated type', () => {
    mocks.useBreaks.mockReturnValue({
      data: [
        { id: 3, staffId: 1, staffName: 'Eli', type: 'Lunch', start: '2026-12-23T10:00:00Z' },
        {
          id: 4,
          staffId: 1,
          staffName: 'Eli',
          type: 'Short',
          start: '2026-12-23T08:00:00Z',
          end: '2026-12-23T08:02:00Z',
          durationMin: 0,
        },
      ],
    });
    render(<Operations />);

    fireEvent.click(screen.getByRole('button', { name: 'Breaks' }));

    expect(screen.getByText('hrOperations.breakInProgress')).toBeInTheDocument();
    expect(screen.getByText('hrOperations.breakTypes.Lunch')).toBeInTheDocument();
    expect(screen.getByText('2 min')).toBeInTheDocument();
    expect(screen.getAllByRole('button', { name: 'hrOperations.endBreak' })).toHaveLength(1);
  });

  it('shows the overtime empty state and refetches on CTA click', () => {
    render(<Operations />);

    fireEvent.click(screen.getByRole('button', { name: 'Overtime' }));

    expect(screen.getByText('hrOperations.emptyOvertimeTitle')).toBeInTheDocument();
    expect(screen.getByText('hrOperations.emptyOvertimeDescription')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'hrCommon.refresh' }));

    expect(mocks.refetchOvertimeAlerts).toHaveBeenCalledOnce();
  });
});

describe('Operations department labor cost', () => {
  beforeEach(() => {
    Object.values(mocks).forEach((m) => {
      if (typeof m === 'function' && 'mockReset' in m && typeof m.mockReset === 'function')
        m.mockReset();
    });

    setAccess(createEffectiveAccess('hr', { isOwner: true }));
    mocks.useStaff.mockReturnValue({
      data: [
        { id: 101, name: 'Ada', department: 'Sales' },
        { id: 102, name: 'Grace', department: 'Engineering' },
      ],
    });
    mocks.usePayroll.mockReturnValue({
      data: [
        {
          id: 7,
          staffId: 101,
          name: 'Ada',
          role: '',
          hoursWorked: 40,
          basePay: 1000,
          overtime: 0,
          deductions: 0,
        },
        {
          id: 8,
          staffId: 102,
          name: 'Grace',
          role: '',
          hoursWorked: 40,
          basePay: 2000,
          overtime: 0,
          deductions: 0,
        },
      ],
    });
    mocks.useSwaps.mockReturnValue({ data: [], refetch: mocks.refetchSwaps });
    mocks.useBreaks.mockReturnValue({ data: [] });
    mocks.useOvertimeAlerts.mockReturnValue({ data: [], refetch: mocks.refetchOvertimeAlerts });
    mocks.useHrSettings.mockReturnValue({ data: { currency: 'USD' } });
    mocks.useAvailability.mockReturnValue({ data: [], refetch: mocks.refetchAvailability });
  });

  // Payroll rows carry the payroll record's own id, which is distinct from the
  // staff id. Matching them by `id` dropped or mixed rows, so the department
  // totals disagreed with the All view.
  it('matches payroll rows to the department through the staff id', () => {
    render(<Operations />);

    fireEvent.change(screen.getByRole('combobox'), { target: { value: 'Sales' } });

    expect(screen.getByText(formatCurrency(1000, 'USD'))).toBeInTheDocument();
    expect(screen.queryByText(formatCurrency(2000, 'USD'))).not.toBeInTheDocument();
  });
});
