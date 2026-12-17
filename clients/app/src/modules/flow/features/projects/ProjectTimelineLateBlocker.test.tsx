import React from 'react';
import { render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ApiTask } from '../../shared/services/flowApi';
import { initTestI18n } from '../../shared/testing/i18n';

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({
  useParams: () => ({ projectId: 'p1' }),
  useNavigate: () => vi.fn(),
}));
vi.mock('../../shared/lib/useProjectRealtime', () => ({ useProjectRealtime: () => {} }));
vi.mock('./ProjectViewTabs', () => ({ default: () => null }));
vi.mock('./useCurrentProject', () => ({
  useCurrentProject: () => ({
    project: { id: 'p1', name: 'Demo project', color: '#3b82f6' },
    isLoading: false,
    loadFailed: false,
    refetch: vi.fn(),
  }),
}));
const tasksState = vi.hoisted(() => ({ data: [] as ApiTask[], isPending: false }));
vi.mock('../tasks/useTasks', () => ({ useTasks: () => tasksState }));
vi.mock('../milestones/useMilestones', () => ({ useMilestones: () => ({ data: [] }) }));
vi.mock('../../shared/lib/dateUtils', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../shared/lib/dateUtils')>()),
  todayIso: () => '2026-11-25',
}));

import ProjectTimeline from './ProjectTimeline';

const apiTask = (over: Partial<ApiTask>): ApiTask => ({
  id: '1',
  projectId: 'p1',
  title: 'Task',
  status: 'todo',
  priority: 'medium',
  assignee: '',
  assigneeInitials: '',
  dueDate: '',
  subtaskCount: 0,
  projectName: 'Demo project',
  ...over,
});

const design = apiTask({
  id: '1',
  identifier: 'T-12',
  title: 'Design',
  startDate: '2026-11-20',
  dueDate: '2026-11-25',
});
const build = apiTask({
  id: '2',
  identifier: 'T-13',
  title: 'Build',
  startDate: '2026-11-23',
  dueDate: '2026-11-28',
  dependencies: ['1'],
});

/** A bar is the only button with a tooltip: the task's title, then its dates. */
const bar = (title: string) => screen.getByTitle(new RegExp(`^${title} · `));
const arrowHeads = (container: HTMLElement) =>
  [...container.querySelectorAll('path[marker-end]')].map((path) =>
    path.getAttribute('marker-end')
  );

beforeEach(async () => {
  await initTestI18n('en');
  tasksState.data = [design, build];
});

describe('ProjectTimeline: a blocker that ends too late (T-585)', () => {
  it('gives the arrow its own head and says why on the blocked bar only', () => {
    const { container } = render(<ProjectTimeline />);

    expect(arrowHeads(container)).toEqual(['url(#timeline-arrow-late)']);
    expect(container.querySelector('marker#timeline-arrow-late')).toBeInTheDocument();
    expect(bar('Build')).toHaveAttribute(
      'title',
      expect.stringMatching(/ · Starts before the end of T-12$/)
    );
    expect(bar('Build')).toHaveAccessibleName(
      expect.stringMatching(/^Build, .+\. Starts before the end of T-12$/)
    );
    expect(bar('Design')).not.toHaveAccessibleName(expect.stringContaining('Starts before'));
  });

  it('names every late blocker, by title when it has no number', () => {
    tasksState.data = [
      design,
      apiTask({ id: '3', title: 'Copy', startDate: '2026-11-21', dueDate: '2026-11-24' }),
      apiTask({ id: '4', title: 'Brief', startDate: '2026-11-20', dueDate: '2026-11-21' }),
      { ...build, dependencies: ['1', '3', '4'] },
    ];
    const { container } = render(<ProjectTimeline />);

    expect(bar('Build')).toHaveAttribute(
      'title',
      expect.stringMatching(/Starts before the end of T-12, Copy$/)
    );
    expect(arrowHeads(container)).toEqual([
      'url(#timeline-arrow)',
      'url(#timeline-arrow-late)',
      'url(#timeline-arrow-late)',
    ]);
  });

  it('clears when the blocked task moves to the day after the blocker ends', () => {
    const { container, rerender } = render(<ProjectTimeline />);
    expect(arrowHeads(container)).toEqual(['url(#timeline-arrow-late)']);

    tasksState.data = [design, { ...build, startDate: '2026-11-26' }];
    rerender(<ProjectTimeline />);
    expect(arrowHeads(container)).toEqual(['url(#timeline-arrow)']);
    expect(bar('Build')).not.toHaveAccessibleName(expect.stringContaining('Starts before'));
  });

  it('does not warn about a finished or cancelled blocker', () => {
    tasksState.data = [{ ...design, status: 'done' }, build];
    const { container, rerender } = render(<ProjectTimeline />);
    expect(arrowHeads(container)).toEqual(['url(#timeline-arrow)']);

    tasksState.data = [{ ...design, status: 'cancelled' }, build];
    rerender(<ProjectTimeline />);
    expect(arrowHeads(container)).toEqual(['url(#timeline-arrow)']);
  });

  it.each([
    ['ar', 'تبدأ قبل انتهاء T-12'],
    ['fr', 'Commence avant la fin de T-12'],
  ])('says it in %s', async (language, why) => {
    await initTestI18n(language);
    render(<ProjectTimeline />);
    expect(bar('Build')).toHaveAccessibleName(expect.stringContaining(why));
  });
});
