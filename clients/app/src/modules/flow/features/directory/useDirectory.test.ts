// @vitest-environment happy-dom
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import React from 'react';

const mockClient = vi.hoisted(() => ({
  listStaffDirectory: vi.fn(),
  listStaff: vi.fn(),
  listDepartments: vi.fn(),
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => mockClient,
}));

import { ApiError } from '@voxire/voxie/hr/staff/v1/client';
import { getDirectoryDenial, useDirectory } from './useDirectory';

const forbidden = (code: string) => new ApiError(403, JSON.stringify({ message: 'denied', code }));

const createWrapper = () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return ({ children }: { children: React.ReactNode }) =>
    React.createElement(QueryClientProvider, { client }, children);
};

describe('useDirectory', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockClient.listStaff.mockResolvedValue({
      staff: [{ id: '1', firstName: 'Jane', lastName: 'Doe', departmentId: '7' }],
    });
    mockClient.listDepartments.mockResolvedValue({ departments: [{ id: '7', name: 'Kitchen' }] });
  });

  it('lists the business once the directory answers', async () => {
    mockClient.listStaffDirectory.mockResolvedValue({ entries: [], total: 1 });
    const { result } = renderHook(() => useDirectory('ja'), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(mockClient.listStaffDirectory).toHaveBeenCalledWith({ page: '1', pageSize: '1' });
    expect(mockClient.listStaff).toHaveBeenCalledWith({ search: 'ja' });
    expect(result.current.data?.members).toEqual([
      expect.objectContaining({ firstName: 'Jane', departmentName: 'Kitchen' }),
    ]);
  });

  // HR managers read the staff list while the directory is off, to plan shifts.
  // Work's Directory page must still follow the company switch.
  it.each([
    ['directory_disabled', 'disabled'],
    ['directory_permission_missing', 'permission'],
  ])('stops at the directory refusal %s without reading the staff list', async (code, denial) => {
    mockClient.listStaffDirectory.mockRejectedValue(forbidden(code));
    const { result } = renderHook(() => useDirectory(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isError).toBe(true));

    expect(getDirectoryDenial(result.current.error)).toBe(denial);
    expect(mockClient.listStaff).not.toHaveBeenCalled();
  });
});
