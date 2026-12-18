import React from 'react';
import { render, screen, fireEvent, within } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import type { ApiTask } from '../../shared/services/flowApi';
import type { ProjectRelease } from './useReleases';
import { initTestI18n } from '../../shared/testing/i18n';

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({
  useParams: () => ({ projectId: 'p1' }),
  useNavigate: () => vi.fn(),
  Link: ({ children }: { children: React.ReactNode }) => <a href="/">{children}</a>,
}));
const state = vi.hoisted(() => ({
  releasesOn: true,
  changelogOn: true,
  developer: true,
  canEdit: true,
}));
vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: (key: string) =>
    key === 'app.flow.releases'
      ? state.releasesOn
      : key === 'app.flow.changelog'
        ? state.changelogOn
        : false,
}));
vi.mock('../projects-v2/useDeveloperMode', () => ({
  useIsDeveloperProject: () => state.developer,
}));
vi.mock('../../shared/lib/useProjectRealtime', () => ({ useProjectRealtime: () => {} }));
const openTask = vi.hoisted(() => vi.fn());
vi.mock('../../shared/lib/useOpenTask', () => ({ useOpenTask: () => openTask }));
vi.mock('../../shared/lib/currentUser', () => ({ useCanEditTask: () => state.canEdit }));
vi.mock('./ProjectViewTabs', () => ({
  default: ({ taskCount, rightSlot }: { taskCount: number; rightSlot?: React.ReactNode }) => (
    <div>
      <output aria-label="tasks">{taskCount}</output>
      {rightSlot}
    </div>
  ),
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
const releases = vi.hoisted(() => ({ data: [] as ProjectRelease[], hasNextPage: false }));
const createRelease = vi.hoisted(() => vi.fn());
const deleteRelease = vi.hoisted(() => vi.fn());
const fetchNextPage = vi.hoisted(() => vi.fn());
vi.mock('./useReleases', () => ({
  MAX_RELEASE_TASKS: 2,
  useProjectReleases: () => ({
    data: { pages: [{ releases: releases.data }] },
    isLoading: false,
    isError: false,
    isPending: false,
    isPaused: false,
    failureCount: 0,
    refetch: vi.fn(),
    hasNextPage: releases.hasNextPage,
    isFetchingNextPage: false,
    fetchNextPage,
  }),
  useCreateRelease: () => ({ mutate: createRelease, isPending: false }),
  useDeleteRelease: () => ({ mutate: deleteRelease, isPending: false }),
  useReleaseChangelog: () => ({ data: undefined, isError: false }),
  useSaveChangelog: () => ({ mutate: vi.fn(), isPending: false }),
  useSetReleaseTaskInternal: () => ({ mutate: vi.fn(), isPending: false }),
}));

import ProjectReleases from './ProjectReleases';

const task = (id: string, title: string, status: ApiTask['status'], releasedVersion?: string) =>
  ({ id, title, status, releasedVersion, taskType: 'feature' }) as unknown as ApiTask;

const shipped: ProjectRelease = {
  id: '2',
  version: 'v1.4',
  source: 'deployment',
  environment: 'production',
  url: 'https://acme.example',
  releasedAt: '2026-11-30T10:00:00Z',
  namedAfterVersion: true,
  tasks: [
    {
      id: '7',
      identifier: 'T-7',
      title: 'Login page',
      taskType: 'feature',
      pullRequests: [{ ref: 'acme/web#7', url: 'https://github.com/acme/web/pull/7' }],
    },
  ],
};

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18n();
  Object.assign(state, { releasesOn: true, changelogOn: true, developer: true, canEdit: true });
  releases.data = [];
  releases.hasNextPage = false;
  tasks.data = [];
});

describe('ProjectReleases (T-378)', () => {
  it('lists each release with its source, tasks and pull requests', () => {
    releases.data = [shipped];
    releases.hasNextPage = true;
    render(<ProjectReleases />);
    const card = screen.getByRole('article', { name: 'v1.4' });
    expect(within(card).getByText(/Production deploy · production/)).toBeInTheDocument();
    expect(within(card).getByText('1 task')).toBeInTheDocument();
    expect(within(card).getByRole('link', { name: 'acme/web#7' })).toHaveAttribute(
      'href',
      'https://github.com/acme/web/pull/7'
    );
    fireEvent.click(within(card).getByRole('button', { name: 'Login page' }));
    expect(openTask).toHaveBeenCalledWith('7');
    fireEvent.click(screen.getByRole('button', { name: 'Show older releases' }));
    expect(fetchNextPage).toHaveBeenCalled();
  });

  it('leaves archived tasks out of the number next to the project name', () => {
    tasks.data = [task('1', 'Open', 'todo'), { ...task('2', 'Put away', 'done'), archived: true }];
    render(<ProjectReleases />);
    expect(screen.getByLabelText('tasks')).toHaveTextContent('1');
  });

  it('undoes a release after confirming', () => {
    releases.data = [shipped];
    render(<ProjectReleases />);
    fireEvent.click(screen.getByRole('button', { name: 'Undo release' }));
    const dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Undo release' }));
    expect(deleteRelease).toHaveBeenCalledWith('2', expect.anything());
  });

  it('marks unreleased tasks released, none ticked for you, up to the cap', () => {
    tasks.data = [
      task('1', 'Still open', 'in_progress'),
      task('2', 'Finished', 'done'),
      task('3', 'Also done', 'done'),
      task('4', 'Shipped before', 'done', 'v1.0'),
    ];
    render(<ProjectReleases />);
    fireEvent.click(screen.getAllByRole('button', { name: 'Mark released' })[0]);
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).queryByText('Shipped before')).toBeNull();
    const boxes = within(dialog).getAllByRole('checkbox');
    expect(boxes.map((b) => (b as HTMLInputElement).checked)).toEqual([false, false, false]);
    fireEvent.click(boxes[0]);
    fireEvent.click(boxes[1]);
    // The cap (2 here) disables the rest.
    expect(boxes[2]).toBeDisabled();
    expect(within(dialog).getByText('A release can list at most 2 tasks.')).toBeInTheDocument();
    const submit = within(dialog).getByRole('button', { name: 'Mark released' });
    expect(submit).toBeDisabled();
    fireEvent.change(within(dialog).getByLabelText('Version'), { target: { value: ' v1.5 ' } });
    fireEvent.click(submit);
    expect(createRelease).toHaveBeenCalledWith(
      { version: 'v1.5', taskIds: ['2', '3'] },
      expect.anything()
    );
  });

  it('hides Mark released and Undo from someone who cannot edit tasks', () => {
    state.canEdit = false;
    releases.data = [shipped];
    render(<ProjectReleases />);
    expect(screen.queryByRole('button', { name: 'Mark released' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Undo release' })).toBeNull();
  });

  it('offers the changelog behind app.flow.changelog, and to viewers only once saved', () => {
    releases.data = [shipped];
    const { unmount } = render(<ProjectReleases />);
    const card = () => screen.getByRole('article', { name: 'v1.4' });
    expect(within(card()).getByRole('button', { name: 'Generate changelog' })).toBeInTheDocument();
    unmount();

    state.changelogOn = false;
    const off = render(<ProjectReleases />);
    expect(within(card()).queryByRole('button', { name: /changelog/i })).toBeNull();
    off.unmount();

    // A viewer has nothing to open until a member saves one.
    Object.assign(state, { changelogOn: true, canEdit: false });
    const viewer = render(<ProjectReleases />);
    expect(within(card()).queryByRole('button', { name: /changelog/i })).toBeNull();
    viewer.unmount();
    releases.data = [{ ...shipped, changelogUpdatedAt: '2026-12-01T10:00:00Z' }];
    render(<ProjectReleases />);
    expect(within(card()).getByRole('button', { name: 'Changelog' })).toBeInTheDocument();
  });

  it('is unavailable with the flag off or on a project without developer features', () => {
    state.releasesOn = false;
    const { unmount } = render(<ProjectReleases />);
    expect(screen.queryByRole('article')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Mark released' })).toBeNull();
    unmount();
    state.releasesOn = true;
    state.developer = false;
    render(<ProjectReleases />);
    expect(screen.queryByRole('button', { name: 'Mark released' })).toBeNull();
  });
});
