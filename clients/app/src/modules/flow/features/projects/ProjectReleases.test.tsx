import React from 'react';
import { render, screen, fireEvent, within } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import type { ApiTask } from '../../shared/services/flowApi';
import type { ProjectRelease } from './useReleases';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) =>
      opts && 'count' in opts ? `${key}:${String(opts.count)}` : key,
    i18n: { language: 'en-US' },
  }),
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({
  useParams: () => ({ projectId: 'p1' }),
  useNavigate: () => vi.fn(),
}));
vi.mock('../../shared/lib/useProjectRealtime', () => ({ useProjectRealtime: () => {} }));
const openTask = vi.hoisted(() => vi.fn());
vi.mock('../../shared/lib/useOpenTask', () => ({ useOpenTask: () => openTask }));
vi.mock('../../shared/lib/currentUser', () => ({ useCanCreateTask: () => true }));
vi.mock('./ProjectViewTabs', () => ({
  default: ({ rightSlot }: { rightSlot?: React.ReactNode }) => <div>{rightSlot}</div>,
}));
vi.mock('./useCurrentProject', () => ({
  useCurrentProject: () => ({
    project: { id: 'p1', name: 'Web', color: '#3b82f6' },
    isLoading: false,
    loadFailed: false,
    refetch: vi.fn(),
  }),
}));
const tasks = vi.hoisted(() => ({ data: [] as ApiTask[] }));
vi.mock('../tasks/useTasks', () => ({ useTasks: () => tasks }));
const releases = vi.hoisted(() => ({ data: [] as ProjectRelease[] }));
const createRelease = vi.hoisted(() => vi.fn());
vi.mock('./useReleases', () => ({
  useProjectReleases: () => ({
    data: releases.data,
    isLoading: false,
    isError: false,
    isPending: false,
    isPaused: false,
    failureCount: 0,
    refetch: vi.fn(),
  }),
  useCreateRelease: () => ({ mutate: createRelease, isPending: false }),
}));

import ProjectReleases from './ProjectReleases';

const task = (id: string, title: string, status: ApiTask['status'], releasedVersion?: string) =>
  ({ id, title, status, releasedVersion, taskType: 'feature' }) as unknown as ApiTask;

beforeEach(() => {
  vi.clearAllMocks();
  releases.data = [];
  tasks.data = [];
});

describe('ProjectReleases (T-378)', () => {
  it('lists each release with its source, tasks and pull requests', () => {
    releases.data = [
      {
        id: '2',
        version: 'v1.4',
        source: 'deployment',
        environment: 'production',
        url: 'https://acme.example',
        releasedAt: '2026-11-30T10:00:00Z',
        tasks: [
          {
            id: '7',
            identifier: 'T-7',
            title: 'Login page',
            taskType: 'feature',
            pullRequests: [{ ref: 'acme/web#7', url: 'https://github.com/acme/web/pull/7' }],
          },
        ],
      },
    ];
    render(<ProjectReleases />);
    const card = screen.getByRole('article', { name: 'v1.4' });
    expect(within(card).getByText(/flow.releases.source.deployment/)).toHaveTextContent(
      'production'
    );
    expect(within(card).getByText('flow.releases.taskCount:1')).toBeInTheDocument();
    expect(within(card).getByRole('link', { name: 'acme/web#7' })).toHaveAttribute(
      'href',
      'https://github.com/acme/web/pull/7'
    );
    fireEvent.click(within(card).getByRole('button', { name: 'Login page' }));
    expect(openTask).toHaveBeenCalledWith('7');
  });

  it('marks unreleased tasks released, with done tasks ticked first', () => {
    tasks.data = [
      task('1', 'Still open', 'in_progress'),
      task('2', 'Finished', 'done'),
      task('3', 'Shipped before', 'done', 'v1.0'),
    ];
    render(<ProjectReleases />);
    expect(screen.getByText('flow.releases.emptyTitle')).toBeInTheDocument();
    fireEvent.click(screen.getAllByRole('button', { name: 'flow.releases.mark' })[0]);

    const dialog = screen.getByRole('dialog');
    expect(within(dialog).queryByText('Shipped before')).toBeNull();
    const boxes = within(dialog).getAllByRole('checkbox');
    expect(boxes).toHaveLength(2);
    expect(boxes[0]).toBeChecked(); // Finished, done first
    expect(boxes[1]).not.toBeChecked();
    const submit = within(dialog).getByRole('button', { name: 'flow.releases.markSubmit' });
    expect(submit).toBeDisabled(); // no version yet
    fireEvent.change(within(dialog).getByLabelText('flow.releases.version'), {
      target: { value: ' v1.5 ' },
    });
    fireEvent.click(boxes[1]);
    fireEvent.click(submit);
    expect(createRelease).toHaveBeenCalledWith(
      { version: 'v1.5', taskIds: ['2', '1'] },
      expect.anything()
    );
  });
});
