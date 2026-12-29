// @vitest-environment happy-dom
import React from 'react';
import { describe, expect, it, vi, beforeEach } from 'vitest';
import { renderHook, act } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

vi.mock('../../shared/services/flowApi', () => ({
  flowApi: {
    listStatuses: vi.fn(),
    createStatus: vi.fn(),
    updateStatus: vi.fn(),
    reorderStatuses: vi.fn(),
    deleteStatus: vi.fn(),
    setTaskStatus: vi.fn(),
  },
}));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  unwrap: vi.fn((value) => value),
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('sonner', () => ({
  toast: { error: vi.fn(), success: vi.fn() },
}));

import { toast } from 'sonner';
import { flowApi } from '../../shared/services/flowApi';
import {
  useCreateStatus,
  useDeleteStatus,
  useReorderStatuses,
  useSetTaskStatus,
  useUpdateStatus,
} from './useStatuses';

function createWrapper() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return {
    client,
    wrapper: ({ children }: { children: React.ReactNode }) =>
      React.createElement(QueryClientProvider, { client }, children),
  };
}

describe('status mutation cache invalidation', () => {
  beforeEach(() => vi.clearAllMocks());

  it('refreshes only lists containing a rejected destination without replaying the write', async () => {
    const { client, wrapper } = createWrapper();
    client.setQueryData(['statuses', 'p-1'], [{ id: '9' }]);
    client.setQueryData(['statuses', 'p-2'], [{ id: '10' }]);
    vi.mocked(flowApi.setTaskStatus).mockRejectedValueOnce(new Error('Missing status'));
    const { result } = renderHook(() => useSetTaskStatus(), { wrapper });
    await act(async () => {
      await expect(result.current.mutateAsync({ taskId: '1', statusId: '9' })).rejects.toThrow();
    });
    expect(client.getQueryState(['statuses', 'p-1'])?.isInvalidated).toBe(true);
    expect(client.getQueryState(['statuses', 'p-2'])?.isInvalidated).toBe(false);
    expect(flowApi.setTaskStatus).toHaveBeenCalledTimes(1);
  });

  it('invalidates task projections after a status update', async () => {
    vi.mocked(flowApi.updateStatus).mockResolvedValue({ status: { id: 's-1' } } as never);
    const { client, wrapper } = createWrapper();
    const spy = vi.spyOn(client, 'invalidateQueries');
    const { result } = renderHook(() => useUpdateStatus('p-1'), { wrapper });

    await act(() =>
      result.current.mutateAsync({
        id: 's-1',
        name: 'Blocked',
        bucket: 'active',
        color: '#000',
      })
    );

    expect(spy).toHaveBeenCalledWith({ queryKey: ['statuses', 'p-1'] });
    expect(spy).toHaveBeenCalledWith({ queryKey: ['tasks'] });
    expect(spy).toHaveBeenCalledWith({ queryKey: ['my-tasks'] });
    expect(spy).toHaveBeenCalledWith({ queryKey: ['task'] });
  });

  it('invalidates detail and My Tasks caches after a status delete', async () => {
    vi.mocked(flowApi.deleteStatus).mockResolvedValue({ reassignedTaskCount: 1 } as never);
    const { client, wrapper } = createWrapper();
    const spy = vi.spyOn(client, 'invalidateQueries');
    const { result } = renderHook(() => useDeleteStatus('p-1'), { wrapper });

    await act(() => result.current.mutateAsync({ id: 's-1', moveToStatusId: 's-2' }));

    expect(spy).toHaveBeenCalledWith({ queryKey: ['my-tasks'] });
    expect(spy).toHaveBeenCalledWith({ queryKey: ['task'] });
    expect(flowApi.deleteStatus).toHaveBeenCalledWith('s-1', 's-2');
  });
});

const apiStatus = (id: string, sortOrder: number) => ({
  id,
  projectId: 'p-1',
  name: `S${id}`,
  bucket: 'active' as const,
  legacyStatus: 'todo',
  color: '#000',
  sortOrder,
  isDefault: false,
  createdAt: '',
});

describe('status reorder', () => {
  beforeEach(() => vi.clearAllMocks());

  it('sends the whole order in one request and shows it before the server answers', async () => {
    let resolve: (value: unknown) => void = () => undefined;
    vi.mocked(flowApi.reorderStatuses).mockReturnValue(
      new Promise((r) => {
        resolve = r;
      }) as never
    );
    const { client, wrapper } = createWrapper();
    client.setQueryData(['statuses', 'p-1'], [apiStatus('1', 0), apiStatus('2', 10)]);
    const spy = vi.spyOn(client, 'invalidateQueries');
    const { result } = renderHook(() => useReorderStatuses('p-1'), { wrapper });

    let done: Promise<unknown> = Promise.resolve();
    await act(async () => {
      done = result.current.mutateAsync(['2', '1']);
    });
    const optimistic = client.getQueryData<{ id: string; sortOrder: number }[]>([
      'statuses',
      'p-1',
    ]);
    expect(optimistic?.map((s) => [s.id, s.sortOrder])).toEqual([
      ['2', 0],
      ['1', 10],
    ]);

    await act(async () => {
      resolve({ statuses: [] });
      await done;
    });
    expect(flowApi.reorderStatuses).toHaveBeenCalledTimes(1);
    expect(flowApi.reorderStatuses).toHaveBeenCalledWith('p-1', ['2', '1']);
    expect(flowApi.updateStatus).not.toHaveBeenCalled();
    expect(spy).toHaveBeenCalledWith({ queryKey: ['statuses', 'p-1'] });
  });

  it('puts the previous order back when the server refuses', async () => {
    vi.mocked(flowApi.reorderStatuses).mockRejectedValue(new Error('400'));
    const { client, wrapper } = createWrapper();
    const before = [apiStatus('1', 0), apiStatus('2', 10)];
    client.setQueryData(['statuses', 'p-1'], before);
    // Keep the rolled-back value observable: the settle-time invalidation
    // would otherwise refetch through the mocked listStatuses.
    vi.spyOn(client, 'invalidateQueries').mockResolvedValue();
    const { result } = renderHook(() => useReorderStatuses('p-1'), { wrapper });

    await act(async () => {
      await result.current.mutateAsync(['2', '1']).catch(() => undefined);
    });

    expect(client.getQueryData(['statuses', 'p-1'])).toEqual(before);
  });

  it('places an inserted status with one reorder after the create', async () => {
    vi.mocked(flowApi.createStatus).mockResolvedValue({ status: apiStatus('9', 11) } as never);
    vi.mocked(flowApi.reorderStatuses).mockResolvedValue({ statuses: [] } as never);
    const { wrapper } = createWrapper();
    const { result } = renderHook(() => useCreateStatus('p-1'), { wrapper });

    await act(() =>
      result.current.mutateAsync({
        name: 'Triage',
        bucket: 'active',
        placeAmong: { ids: ['1', '2'], index: 1 },
      })
    );

    expect(flowApi.createStatus).toHaveBeenCalledWith(
      expect.not.objectContaining({ placeAmong: expect.anything() })
    );
    expect(flowApi.reorderStatuses).toHaveBeenCalledTimes(1);
    expect(flowApi.reorderStatuses).toHaveBeenCalledWith('p-1', ['1', '9', '2']);
    expect(flowApi.updateStatus).not.toHaveBeenCalled();
  });
});

describe('a status name that is already used', () => {
  beforeEach(() => vi.clearAllMocks());

  const refused = (status: number, body = '{}'): Error =>
    Object.assign(new Error('refused'), { status, body });
  const edit = { id: '1', name: 'Done', bucket: 'active', color: '#8b5cf6' };

  it.each([
    [409, 'flowToasts.status.nameTaken'],
    [500, 'flowToasts.status.createFailed'],
  ])('answers a create refused with %i by %s', async (status, message) => {
    vi.mocked(flowApi.createStatus).mockRejectedValue(refused(status));
    const { wrapper } = createWrapper();
    const { result } = renderHook(() => useCreateStatus('p-1'), { wrapper });
    await act(async () => {
      await result.current.mutateAsync({ name: 'Done', bucket: 'active' }).catch(() => undefined);
    });
    expect(toast.error).toHaveBeenCalledTimes(1);
    expect(toast.error).toHaveBeenCalledWith(message);
  });

  it('is not the answer to a changed business', async () => {
    vi.mocked(flowApi.createStatus).mockRejectedValue(refused(409, '{"code":"business_mismatch"}'));
    const { wrapper } = createWrapper();
    const { result } = renderHook(() => useCreateStatus('p-1'), { wrapper });
    await act(async () => {
      await result.current.mutateAsync({ name: 'Done', bucket: 'active' }).catch(() => undefined);
    });
    expect(toast.error).toHaveBeenCalledWith('flowToasts.status.createFailed');
  });

  it.each([
    [409, 'flowToasts.status.nameTaken'],
    [500, 'flowToasts.status.updateFailed'],
  ])('answers a rename refused with %i by %s', async (status, message) => {
    vi.mocked(flowApi.updateStatus).mockRejectedValue(refused(status));
    const { wrapper } = createWrapper();
    const { result } = renderHook(() => useUpdateStatus('p-1'), { wrapper });
    await act(async () => {
      await result.current.mutateAsync(edit).catch(() => undefined);
    });
    expect(toast.error).toHaveBeenCalledTimes(1);
    expect(toast.error).toHaveBeenCalledWith(message);
  });
});

describe('History of an open task', () => {
  // The panel reads History from its own query, and ignores the realtime event
  // of a change its reader made.
  it.each([
    [
      'a status change',
      function useChange() {
        const mutation = useSetTaskStatus();
        return async () => {
          await mutation.mutateAsync({ taskId: 't-1', statusId: '2' });
        };
      },
    ],
    [
      'a deleted status',
      function useChange() {
        const mutation = useDeleteStatus('p-1');
        return async () => {
          await mutation.mutateAsync({ id: '1', moveToStatusId: '2' });
        };
      },
    ],
  ])('is asked for again after %s', async (_name, useChange) => {
    vi.mocked(flowApi.setTaskStatus).mockResolvedValue({ status: 'done' } as never);
    vi.mocked(flowApi.deleteStatus).mockResolvedValue({ reassignedTaskCount: 1 } as never);
    const { client, wrapper } = createWrapper();
    client.setQueryData(['task-activity', 't-1'], []);
    const { result } = renderHook(useChange, { wrapper });
    await act(result.current);
    expect(client.getQueryState(['task-activity', 't-1'])?.isInvalidated).toBe(true);
  });
});
