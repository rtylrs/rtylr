import React from 'react';
import { render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({ useListPayrollRuns: vi.fn() }));

vi.mock('../../shared/hooks/queries/usePayroll', () => ({
  useListPayrollRuns: mocks.useListPayrollRuns,
  useTriggerPayrollRun: () => ({ mutate: vi.fn(), isPending: false }),
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useHrSettings: () => ({ data: { currency: 'USD' } }),
}));

vi.mock('../../shared/lib/hrPermissions', () => ({ canHrPermission: () => true }));

vi.mock('../../shared/components/PayrollConfigGuard', () => ({
  PayrollConfigRequired: () => null,
  usePayrollConfigured: () => true,
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children: React.ReactNode }) => <a href="/">{children}</a>,
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, options?: { count?: number }) =>
      options?.count === undefined ? key : `${key}:${options.count}`,
  }),
}));

import Payroll from './Payroll';

const run = {
  periodStart: '2026-11-01',
  periodEnd: '2026-11-30',
  status: 'approved',
  totalNet: 1850,
};

describe('Payroll', () => {
  beforeEach(() => {
    mocks.useListPayrollRuns.mockReset();
  });

  it('asks for head counts instead of everyone’s pay, and shows them', () => {
    mocks.useListPayrollRuns.mockReturnValue({
      data: { runs: [{ ...run, id: '7', entries: [], employeeCount: 5001 }], total: 1 },
      isLoading: false,
    });

    render(<Payroll />);

    expect(mocks.useListPayrollRuns).toHaveBeenCalledWith(
      { limit: 50, offset: 0, summary: true },
      { enabled: true }
    );
    expect(screen.getByText(/hrPayroll\.employeeCount:5001/)).toBeInTheDocument();
  });

  it('still counts people when the server sends their pay instead', () => {
    mocks.useListPayrollRuns.mockReturnValue({
      data: { runs: [{ ...run, id: '7', entries: [{}, {}, {}] }], total: 1 },
      isLoading: false,
    });

    render(<Payroll />);

    expect(screen.getByText(/hrPayroll\.employeeCount:3/)).toBeInTheDocument();
  });
});
