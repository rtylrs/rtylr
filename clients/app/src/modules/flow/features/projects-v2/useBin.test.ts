// @vitest-environment happy-dom
import React from 'react';
import { describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock('../../shared/lib/clients', () => ({
  projectV2: {
    restoreProject: vi.fn().mockResolvedValue({}),
    purgeProject: vi.fn().mockResolvedValue({}),
  },
}));

import { usePurgeProject, useRestoreProject } from './useBin';

describe('useRestoreProject', () => {
  it.each([
    'tasks',
    'my-tasks',
    'milestones',
    'cycles',
    'projects',
    'project-v2',
    'archived-projects',
  ])('asks for %s again, so the project comes back with its work', async (key) => {
    const client = new QueryClient();
    client.setQueryData([key, 'list'], []);
    const { result } = renderHook(() => useRestoreProject(), {
      wrapper: ({ children }: { children: React.ReactNode }) =>
        React.createElement(QueryClientProvider, { client }, children),
    });
    await act(() => result.current.mutateAsync('p-2'));
    expect(client.getQueryState([key, 'list'])?.isInvalidated).toBe(true);
  });
});

describe('usePurgeProject', () => {
  // The Archive page lists a task archived on its own, also from a project in
  // the bin, so purging the project has to drop it there too.
  it.each(['tasks', 'archived-projects'])('asks for %s again', async (key) => {
    const client = new QueryClient();
    client.setQueryData([key, 'list'], []);
    const { result } = renderHook(() => usePurgeProject(), {
      wrapper: ({ children }: { children: React.ReactNode }) =>
        React.createElement(QueryClientProvider, { client }, children),
    });
    await act(() => result.current.mutateAsync('p-2'));
    expect(client.getQueryState([key, 'list'])?.isInvalidated).toBe(true);
  });
});
