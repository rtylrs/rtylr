import React from 'react';
import { render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  useListMyPayrollRuns: vi.fn(),
  useHrSettings: vi.fn(),
  refetch: vi.fn(),
}));

vi.mock('../../shared/hooks/queries/usePayroll', () => ({
  useListMyPayrollRuns: mocks.useListMyPayrollRuns,
}));

vi.mock('../../shared/hooks/useHrExtras', () => ({
  useHrSettings: mocks.useHrSettings,
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, to }: { children: React.ReactNode; to: string }) => (
    <a href={to}>{children}</a>
  ),
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@voxire/ui', () => ({
  EmptyState: ({ title, description }: { title: string; description?: string }) => (
    <div>
      <span>{title}</span>
      {description && <span>{description}</span>}
    </div>
  ),
}));

import MyPaySlips from './MyPaySlips';

describe('MyPaySlips', () => {
  beforeEach(() => {
    mocks.useListMyPayrollRuns.mockReset();
    mocks.useHrSettings.mockReset();
    mocks.refetch.mockReset();
    mocks.useHrSettings.mockReturnValue({ data: { currency: 'USD' } });
  });

  it('shows the employee empty state without requiring payroll config', () => {
    mocks.useListMyPayrollRuns.mockReturnValue({
      data: { runs: [], total: 0 },
      isLoading: false,
      refetch: mocks.refetch,
    });

    render(<MyPaySlips />);

    expect(mocks.useListMyPayrollRuns).toHaveBeenCalledWith({ limit: 50, offset: 0 });
    expect(screen.getByText('hrPayroll.paySlip.emptyTitle')).toBeInTheDocument();
    expect(screen.queryByText('hrPayroll.configRequired')).not.toBeInTheDocument();
  });

  it('lists completed pay slips for the signed-in employee', () => {
    mocks.useListMyPayrollRuns.mockReturnValue({
      data: {
        runs: [
          {
            id: '7',
            periodStart: '2026-11-01',
            periodEnd: '2026-11-30',
            status: 'approved',
            totalNet: 1850,
          },
        ],
        total: 1,
      },
      isLoading: false,
      refetch: mocks.refetch,
    });

    render(<MyPaySlips />);

    expect(screen.getByText('2026-11-01, 2026-11-30')).toBeInTheDocument();
    expect(screen.getByText('hrPayroll.statuses.approved')).toBeInTheDocument();
  });
});
