// @vitest-environment happy-dom
import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

const client = vi.hoisted(() => ({
  listNotificationLevels: vi.fn(),
  setNotificationLevel: vi.fn(),
}));
const state = vi.hoisted(() => ({ projects: [] as unknown[] }));

vi.mock('../../../../shared/lib/clients', () => ({ notificationClient: client }));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }));
vi.mock('../../shared/components/ProjectIcon', () => ({ default: () => null }));
vi.mock('../projects/useProjects', () => ({ useProjects: () => ({ data: state.projects }) }));
vi.mock('../../shared/lib/projectMapper', () => ({ apiProjectToProject: (p: unknown) => p }));

import ProjectLevels from './ProjectLevels';

const renderList = () => {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={queryClient}>
      <ProjectLevels />
    </QueryClientProvider>
  );
};

beforeEach(() => {
  vi.clearAllMocks();
  state.projects = [
    { id: '2', name: 'Website', color: '#000' },
    { id: '1', name: 'Bakery launch', color: '#000' },
    { id: '3', name: 'Old work', color: '#000', archivedAt: '2026-10-01T00:00:00Z' },
  ];
  client.listNotificationLevels.mockResolvedValue({
    levels: [{ app: 'flow', scopeType: 'project', scopeId: '2', level: 'all' }],
  });
  client.setNotificationLevel.mockResolvedValue({});
});

describe('ProjectLevels', () => {
  it('lists open projects by name with each one’s level', async () => {
    renderList();
    const selects = await screen.findAllByRole('combobox');
    expect(selects.map((s) => s.getAttribute('id'))).toEqual([
      'flow-project-level-1',
      'flow-project-level-2',
    ]);
    expect(screen.getByLabelText('Bakery launch')).toHaveValue('default');
    await waitFor(() => expect(screen.getByLabelText('Website')).toHaveValue('all'));
    expect(screen.queryByText('Old work')).not.toBeInTheDocument();
  });

  it('saves the level picked for a project', async () => {
    renderList();
    const select = await screen.findByLabelText('Bakery launch');
    // The refetch after saving reads the stored level back, as the API does.
    client.listNotificationLevels.mockResolvedValue({
      levels: [
        { app: 'flow', scopeType: 'project', scopeId: '2', level: 'all' },
        { app: 'flow', scopeType: 'project', scopeId: '1', level: 'mute' },
      ],
    });
    fireEvent.change(select, { target: { value: 'mute' } });
    await waitFor(() =>
      expect(client.setNotificationLevel).toHaveBeenCalledWith({
        app: 'flow',
        scopeType: 'project',
        scopeId: '1',
        level: 'mute',
      })
    );
    await waitFor(() => expect(screen.getByLabelText('Bakery launch')).toHaveValue('mute'));
  });

  it('says when there are no open projects', async () => {
    state.projects = [];
    renderList();
    expect(await screen.findByText('flow.notifyLevel.noProjects')).toBeInTheDocument();
  });
});
