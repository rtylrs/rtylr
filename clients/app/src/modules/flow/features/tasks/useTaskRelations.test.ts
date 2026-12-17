// @vitest-environment happy-dom
import React from 'react';
import { describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

vi.mock('@voxire/api', () => ({ unwrap: vi.fn((value) => value) }));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock('../../shared/services/i18next', () => ({ default: { t: (key: string) => key } }));
vi.mock('../../shared/services/flowApi', () => ({
  flowApi: {
    addTaskRelation: vi.fn().mockResolvedValue({}),
    removeTaskRelation: vi.fn().mockResolvedValue({}),
  },
}));

import { useAddTaskRelation, useRemoveTaskRelation } from './useTaskRelations';

describe('relation changes', () => {
  it.each([
    [
      'adding',
      () => useAddTaskRelation(),
      { taskId: 't-1', otherTaskId: 't-2', type: 'blocks', direction: 'outward' },
    ],
    [
      'removing',
      () => useRemoveTaskRelation(),
      { taskId: 't-1', relationId: 'r-1', otherTaskId: 't-2' },
    ],
  ])('asks for the History of both tasks again after %s one', async (_name, hook, input) => {
    const client = new QueryClient();
    for (const id of ['t-1', 't-2']) client.setQueryData(['task-activity', id], []);
    const { result } = renderHook(hook, {
      wrapper: ({ children }: { children: React.ReactNode }) =>
        React.createElement(QueryClientProvider, { client }, children),
    });
    await act(() => result.current.mutateAsync(input as never));
    for (const id of ['t-1', 't-2']) {
      expect(client.getQueryState(['task-activity', id])?.isInvalidated).toBe(true);
    }
  });
});
