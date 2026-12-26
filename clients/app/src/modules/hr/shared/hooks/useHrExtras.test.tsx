import React from 'react';
import { renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  getSettings: vi.fn(),
  getMyEmployee: vi.fn(),
  expiringDocuments: vi.fn(),
  listOvertimeAlerts: vi.fn(),
  listBenefits: vi.fn(),
  listMyBenefitEnrollments: vi.fn(),
}));

vi.mock('../services/hrExtras', () => ({
  hrExtras: {
    getSettings: mocks.getSettings,
    getMyEmployee: mocks.getMyEmployee,
    expiringDocuments: mocks.expiringDocuments,
    listOvertimeAlerts: mocks.listOvertimeAlerts,
  },
}));

vi.mock('@voxire/api', () => ({
  unwrap: (value: unknown) => value,
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
  createOneKitClient: () => ({
    listBenefits: mocks.listBenefits,
    listMyBenefitEnrollments: mocks.listMyBenefitEnrollments,
  }),
}));

vi.mock('sonner', () => ({
  toast: { error: vi.fn(), success: vi.fn() },
}));

import {
  useHrSettings,
  useMyEmployeeId,
  useBirthdays,
  useExpiringDocuments,
  useOvertimeAlerts,
  useBenefits,
  useMyBenefitEnrollments,
} from './useHrExtras';

const settings = {
  workWeekStart: 'Monday' as const,
  overtimeAfterHours: 40,
  ptoPolicyDays: 20,
  currency: 'USD' as const,
  weeklyHours: 40,
};

function createWrapper(): React.FC<{ children: React.ReactNode }> {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return ({ children }) => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
}

describe('useHrSettings', () => {
  beforeEach(() => {
    mocks.getSettings.mockReset();
  });

  it('keeps the saved week start and default work schedule id', async () => {
    mocks.getSettings.mockResolvedValue({
      config: { workWeekStart: 'Sunday', defaultWorkScheduleId: 42 },
    });
    const { result } = renderHook(() => useHrSettings(), { wrapper: createWrapper() });
    await waitFor(() =>
      expect(result.current.data).toMatchObject({
        workWeekStart: 'Sunday',
        defaultWorkScheduleId: '42',
      })
    );
  });

  it('unwraps the /hr/config response envelope before parsing settings', async () => {
    mocks.getSettings.mockResolvedValue({ config: settings });

    const { result } = renderHook(() => useHrSettings(), { wrapper: createWrapper() });

    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(result.current.data).toEqual(settings);
  });

  it('normalizes the /hr/config payload shape returned by onion', async () => {
    mocks.getSettings.mockResolvedValue({
      config: {
        id: '10',
        defaultCurrency: 'EUR',
        defaultTimezone: 'Europe/Berlin',
        overtimeEnabled: true,
        overtimeMultiplier: 1.5,
        directoryEnabled: false,
      },
    });

    const { result } = renderHook(() => useHrSettings(), { wrapper: createWrapper() });

    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(result.current.data).toEqual({
      workWeekStart: 'Monday',
      overtimeAfterHours: 40,
      ptoPolicyDays: 20,
      currency: 'EUR',
      weeklyHours: 40,
    });
  });
});

describe('useMyEmployeeId', () => {
  beforeEach(() => {
    mocks.getMyEmployee.mockReset();
  });

  it("resolves the caller's own hr_employees.id from /hr/employees/me, not the hub auth user id", async () => {
    mocks.getMyEmployee.mockResolvedValue({ employee: { id: '4201' } });

    const { result } = renderHook(() => useMyEmployeeId(), { wrapper: createWrapper() });

    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(result.current.data).toBe(4201);
  });
});

describe('useBenefits', () => {
  beforeEach(() => {
    mocks.listBenefits.mockReset();
  });

  it('maps hr.benefit.v1 BenefitPlan fields into the UI shape instead of hitting the dead /hr/benefits REST route', async () => {
    mocks.listBenefits.mockResolvedValue({
      plans: [
        {
          id: '9001',
          ownerId: '42',
          name: 'Premium Health',
          type: 'health',
          provider: 'Acme Insurance',
          costEmployer: 150,
          costEmployee: 25,
          isActive: true,
          createdAt: '2026-01-01T00:00:00Z',
        },
      ],
    });

    const { result } = renderHook(() => useBenefits(), { wrapper: createWrapper() });

    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(result.current.data).toEqual([
      {
        id: '9001',
        name: 'Premium Health',
        category: 'Health',
        carrier: 'Acme Insurance',
        monthlyCost: 25,
      },
    ]);
    expect(mocks.listBenefits).toHaveBeenCalledWith({});
  });
});

describe('useMyBenefitEnrollments', () => {
  beforeEach(() => {
    mocks.listMyBenefitEnrollments.mockReset();
  });

  it('loads every enrollment page so older history is not hidden', async () => {
    const firstPage = Array.from({ length: 500 }, (_, index) => ({
      id: String(index + 1),
      planId: String(index + 1),
      status: 'active',
      enrolledAt: '2026-01-01T00:00:00Z',
    }));
    const secondPage = [
      {
        id: '501',
        planId: '501',
        status: 'cancelled',
        enrolledAt: '2026-01-01T00:00:00Z',
      },
    ];
    mocks.listMyBenefitEnrollments.mockImplementation(async ({ page }: { page?: number }) => ({
      enrollments: page === 1 ? firstPage : secondPage,
      pagination: {
        page: page ?? 1,
        limit: 500,
        total: 501,
        hasNext: page === 1,
      },
    }));

    const { result } = renderHook(() => useMyBenefitEnrollments(), {
      wrapper: createWrapper(),
    });

    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(result.current.data).toHaveLength(501);
    expect(mocks.listMyBenefitEnrollments).toHaveBeenNthCalledWith(1, {
      page: 1,
      limit: 500,
    });
    expect(mocks.listMyBenefitEnrollments).toHaveBeenNthCalledWith(2, {
      page: 2,
      limit: 500,
    });
  });
});

describe('dashboard alert and birthday hooks', () => {
  beforeEach(() => {
    mocks.expiringDocuments.mockReset();
    mocks.listOvertimeAlerts.mockReset();
  });

  it('returns an empty list from useBirthdays without issuing a dead /hr/staff request', () => {
    const { result } = renderHook(() => useBirthdays(), { wrapper: createWrapper() });

    expect(result.current.data).toEqual([]);
    expect(result.current.isFetching).toBe(false);
  });

  it('does not fetch overtime alerts or expiring documents when disabled', () => {
    renderHook(() => useOvertimeAlerts({ enabled: false }), { wrapper: createWrapper() });
    renderHook(() => useExpiringDocuments(30, { enabled: false }), { wrapper: createWrapper() });

    expect(mocks.listOvertimeAlerts).not.toHaveBeenCalled();
    expect(mocks.expiringDocuments).not.toHaveBeenCalled();
  });
});
