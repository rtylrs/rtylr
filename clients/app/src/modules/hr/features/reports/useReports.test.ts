import React from 'react';
import { act, renderHook } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ok } from '@voxire/api';

const mocks = vi.hoisted(() => ({
  post: vi.fn(),
}));

vi.mock('../../shared/lib/clients', () => ({
  hrTransport: {
    post: mocks.post,
  },
}));

import { useGenerateReport } from './useReports';

const createWrapper = () => {
  const client = new QueryClient({
    defaultOptions: { mutations: { retry: false } },
  });
  return ({ children }: { children: React.ReactNode }) =>
    React.createElement(QueryClientProvider, { client }, children);
};

describe('useGenerateReport (T-923)', () => {
  beforeEach(() => {
    mocks.post.mockReset();
  });

  it('sends flat snake_case parameters and normalizes the backend snake_case response', async () => {
    mocks.post.mockResolvedValue(
      ok({
        report_type: 'headcount',
        generated_at: 1700000000,
        columns: ['department', 'location', 'employment_type', 'status', 'employee_count'],
        rows: [
          {
            department: 'Cafe Ops',
            location: 'Hamra',
            employment_type: 'full_time',
            status: 'active',
            employee_count: 3,
          },
        ],
      })
    );

    const { result } = renderHook(() => useGenerateReport(), {
      wrapper: createWrapper(),
    });

    const payload = await act(() =>
      result.current.mutateAsync({
        reportType: 'headcount',
        dateFrom: '2026-11-12',
        dateTo: '2026-12-12',
        departmentId: 5,
        locationId: 2,
        format: 'json',
      })
    );

    expect(mocks.post).toHaveBeenCalledWith('/hr/reports/generate', {
      report_type: 'headcount',
      date_from: '2026-11-12',
      date_to: '2026-12-12',
      department_id: 5,
      location_id: 2,
      format: 'json',
    });

    expect(payload).toEqual({
      reportType: 'headcount',
      generatedAt: 1700000000,
      columns: ['department', 'location', 'employment_type', 'status', 'employee_count'],
      rows: [
        {
          department: 'Cafe Ops',
          location: 'Hamra',
          employment_type: 'full_time',
          status: 'active',
          employee_count: 3,
        },
      ],
      summary: {},
    });
  });

  it('aligns camelCase row keys transformed by hrTransport with snake_case columns', async () => {
    mocks.post.mockResolvedValue(
      ok({
        reportType: 'headcount',
        generatedAt: 1700000000,
        columns: ['department', 'location', 'employment_type', 'status', 'employee_count'],
        rows: [
          {
            department: 'Cafe Ops',
            location: 'Hamra',
            employmentType: 'full_time',
            status: 'active',
            employeeCount: 3,
          },
        ],
      })
    );

    const { result } = renderHook(() => useGenerateReport(), {
      wrapper: createWrapper(),
    });

    const payload = await act(() =>
      result.current.mutateAsync({
        reportType: 'headcount',
        dateFrom: '2026-11-12',
        dateTo: '2026-12-12',
        format: 'json',
      })
    );

    expect(payload.rows[0].employment_type).toBe('full_time');
    expect(payload.rows[0].employee_count).toBe(3);
  });
});
