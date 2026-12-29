// @vitest-environment happy-dom
import React from 'react';
import { describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  unwrap: vi.fn((value) => value),
}));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock('../../shared/services/i18next', () => ({ default: { t: (key: string) => key } }));
vi.mock('../../shared/services/flowApi', () => ({
  flowApi: {
    addTaskRelation: vi.fn().mockResolvedValue({}),
    removeTaskRelation: vi.fn().mockResolvedValue({}),
  },
}));

import { toast } from 'sonner';
import { flowApi } from '../../shared/services/flowApi';
import { useAddTaskRelation, useRemoveTaskRelation } from './useTaskRelations';

describe('relation changes', () => {
  it.each([
    [
      'adding',
      function useChange() {
        const mutation = useAddTaskRelation();
        return async () => {
          await mutation.mutateAsync({
            taskId: 't-1',
            otherTaskId: 't-2',
            type: 'blocks',
            direction: 'outward',
          });
        };
      },
    ],
    [
      'removing',
      function useChange() {
        const mutation = useRemoveTaskRelation();
        return async () => {
          await mutation.mutateAsync({ taskId: 't-1', relationId: 'r-1', otherTaskId: 't-2' });
        };
      },
    ],
  ])('asks for the History of both tasks again after %s one', async (_name, useChange) => {
    const client = new QueryClient();
    for (const id of ['t-1', 't-2']) client.setQueryData(['task-activity', id], []);
    const { result } = renderHook(useChange, {
      wrapper: ({ children }: { children: React.ReactNode }) =>
        React.createElement(QueryClientProvider, { client }, children),
    });
    await act(result.current);
    for (const id of ['t-1', 't-2']) {
      expect(client.getQueryState(['task-activity', id])?.isInvalidated).toBe(true);
    }
  });

  it.each([
    ['a link that exists', '{}', 'flow.taskDetail.relationConflict'],
    ['a changed business', '{"code":"business_mismatch"}', 'flowToasts.task.updateFailed'],
  ])('names the reason of a refused link: %s', async (_name, body, key) => {
    vi.mocked(flowApi.addTaskRelation).mockRejectedValueOnce(
      Object.assign(new Error('refused'), { status: 409, body })
    );
    const { result } = renderHook(() => useAddTaskRelation(), {
      wrapper: ({ children }: { children: React.ReactNode }) =>
        React.createElement(QueryClientProvider, { client: new QueryClient() }, children),
    });
    await act(() =>
      result.current
        .mutateAsync({ taskId: 't-1', otherTaskId: 't-2', type: 'blocks', direction: 'outward' })
        .then(
          () => undefined,
          () => undefined
        )
    );
    expect(toast.error).toHaveBeenLastCalledWith(key);
  });
});
