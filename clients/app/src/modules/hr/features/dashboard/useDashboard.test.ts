import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import React from 'react';

const mocks = vi.hoisted(() => ({
  getHRDashboard: vi.fn(),
  getDashboardWidgets: vi.fn(),
  updateDashboardWidgets: vi.fn(),
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({
    getHRDashboard: mocks.getHRDashboard,
    getDashboardWidgets: mocks.getDashboardWidgets,
    updateDashboardWidgets: mocks.updateDashboardWidgets,
  }),
}));

import { useHRDashboard, useGetDashboard } from './useDashboard';

const createWrapper = () => {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return ({ children }: { children: React.ReactNode }) =>
    React.createElement(QueryClientProvider, { client }, children);
};

describe('useHRDashboard', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('parses the GetHRDashboardResponse stats envelope into dashboard metrics', async () => {
    mocks.getHRDashboard.mockResolvedValue({
      stats: {
        totalStaff: '15',
        onShiftToday: '4',
        pendingTimeOff: '2',
        payrollDraft: '1',
      },
    });
    const { result } = renderHook(() => useHRDashboard(), {
      wrapper: createWrapper(),
    });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(mocks.getHRDashboard).toHaveBeenCalledWith({});
    expect(result.current.data).toEqual({
      totalStaff: 15,
      onShiftToday: 4,
      openPositions: 0,
      monthlyPayroll: 0,
      recentActivity: [],
      todayAtGlance: {
        shiftsScheduled: 4,
        newApplications: 0,
        pendingApprovals: 2,
      },
    });
  });

  it('starts in loading state', () => {
    mocks.getHRDashboard.mockReturnValue(new Promise(() => {}));
    const { result } = renderHook(() => useHRDashboard(), {
      wrapper: createWrapper(),
    });
    expect(result.current.isLoading).toBe(true);
  });

  it('handles error state', async () => {
    mocks.getHRDashboard.mockRejectedValue(new Error('Server error'));
    const { result } = renderHook(() => useHRDashboard(), {
      wrapper: createWrapper(),
    });
    await waitFor(() => expect(result.current.isError).toBe(true));
    expect(result.current.error).toBeInstanceOf(Error);
  });
});

describe('useGetDashboard', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('parses widgets returned by DashboardServiceClient.getDashboardWidgets', async () => {
    mocks.getDashboardWidgets.mockResolvedValue({
      widgets: [
        {
          id: '10',
          ownerId: '2',
          roleId: '0',
          widgetType: 'headcount',
          positionX: 0,
          positionY: 0,
          width: 4,
          height: 1,
          config: 'e30=',
          createdAt: '1767225600',
          updatedAt: '1767225600',
        },
      ],
      data: {},
    });
    const { result } = renderHook(() => useGetDashboard(), {
      wrapper: createWrapper(),
    });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(result.current.data?.widgets).toHaveLength(1);
    expect(result.current.data?.widgets[0]).toMatchObject({
      id: 10,
      widgetType: 'headcount',
      width: 4,
    });
  });
});
