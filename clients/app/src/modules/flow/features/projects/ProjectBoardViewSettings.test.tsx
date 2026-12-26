import React from 'react';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import ProjectBoard from './ProjectBoard';
import { initTestI18n } from '../../shared/testing/i18n';
import { accountViews } from '../../shared/lib/accountViewsFake';

const mutation = vi.hoisted(() => ({ mutate: vi.fn(), isPending: false }));

// A tiny router: the board's filters live in `?filter=`, so the mock keeps one
// search object and re-renders whoever reads it when navigate replaces it.
const router = vi.hoisted(() => {
  let search: Record<string, unknown> = {};
  const listeners = new Set<() => void>();
  return {
    get: () => search,
    set: (next: Record<string, unknown>) => {
      search = next;
      listeners.forEach((l) => l());
    },
    subscribe: (l: () => void) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
  };
});

const projectFields = vi.hoisted(() => ({ data: [] as unknown[] }));
const saveAsView = vi.hoisted(() => ({ save: vi.fn(), pending: false }));
// Custom fields come from their own query; none are defined unless a test adds one.
// The project bell reads the caller's levels from the server; it has its own tests.
// The Releases tab reads developer mode (T-378); these screens test other things.
// The person's view comes from their account; it has its own tests.
vi.mock('../../shared/lib/projectViewSync', () => import('../../shared/lib/accountViewsFake'));
vi.mock('../projects-v2/useDeveloperMode', () => ({ useIsDeveloperProject: () => false }));
vi.mock('./components/ProjectNotifyMenu', () => ({ default: () => null }));
vi.mock('./useFields', () => ({
  useProjectFields: () => projectFields,
  useSetTaskFieldValues: () => ({ mutate: vi.fn(), isPending: false }),
}));
vi.mock('../views/useSaveFiltersAsView', () => ({
  projectFiltersForView: (filters: unknown) => filters,
  useSaveFiltersAsView: () => saveAsView,
}));
vi.mock('@tanstack/react-router', async () => {
  const React = await import('react');
  return {
    useParams: () => ({ projectId: '2' }),
    useLocation: () => ({ pathname: '/flow/p/2' }),
    useSearch: () => React.useSyncExternalStore(router.subscribe, router.get),
    useNavigate:
      () => (opts: { search: (prev: Record<string, unknown>) => Record<string, unknown> }) =>
        router.set(opts.search(router.get())),
    Link: ({ children, to, ...props }: React.PropsWithChildren<{ to: string }>) => (
      <a href={to} {...props}>
        {children}
      </a>
    ),
  };
});
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@voxire/config', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@voxire/config')>();
  return {
    ...actual,
    useFeatureFlag: () => false,
    FLAG_KEYS: { ...actual.FLAG_KEYS, APP_FLOW_PREVIEW_ROUTES: 'app.flow.previewRoutes' },
  };
});
vi.mock('../../shared/lib/currentUser', () => ({
  useCanCreateTask: () => true,
  useCanEditTask: () => true,
  useCanDeleteResource: () => true,
  useCanAdministerProject: () => true,
  useCurrentUserId: () => '1',
}));
vi.mock('../../shared/lib/useOpenTask', () => ({ useOpenTask: () => vi.fn() }));
vi.mock('../../shared/lib/useProjectRealtime', () => ({ useProjectRealtime: () => undefined }));
vi.mock('./useCurrentProject', () => ({
  useCurrentProject: () => ({
    project: { id: '2', name: 'Investment Hub', color: '#6366f1' },
    isLoading: false,
    loadFailed: false,
  }),
}));
vi.mock('./useProjectMembers', () => ({
  useProjectMembers: () => ({
    data: [
      { userId: '1', name: 'Abed Amouneh' },
      { userId: '2', name: 'Ahmad Tarabein' },
    ],
  }),
}));
// Stable arrays, as react-query hands back the same data between renders.
const plans = vi.hoisted(() => ({
  cycles: { data: [{ id: '4', name: 'Sprint 4' }] },
  milestones: { data: [{ id: '5', name: 'Beta launch' }] },
  labels: {
    data: [
      { id: 7, name: 'Design', color: '#f00', createdAt: '' },
      { id: 8, name: 'Backend', color: '#00f', createdAt: '' },
    ],
  },
}));
vi.mock('../cycles/useCycles', () => ({ useCycles: () => plans.cycles }));
vi.mock('../milestones/useMilestones', () => ({ useMilestones: () => plans.milestones }));
// Cards render the blocked badge, whose relations hook reads the Flow API.
vi.mock('../tasks/useTaskRelations', () => ({
  useTaskRelations: () => ({ data: undefined, isPending: true }),
}));
vi.mock('../tasks/useLabels', async () => {
  const { useQuery } = await import('@tanstack/react-query');
  return { useLabels: () => useQuery({ queryKey: ['labels'], queryFn: () => plans.labels.data, initialData: plans.labels.data, staleTime: Infinity }) };
});
vi.mock('./useColumns', () => ({ useMoveTaskToColumn: () => mutation }));

const DAY = 24 * 60 * 60 * 1000;
const daysAgo = (n: number): string => new Date(Date.now() - n * DAY).toISOString();

const status = (id: string, name: string, sortOrder: number, bucket = 'active') => ({
  id,
  projectId: '2',
  name,
  bucket,
  legacyStatus: bucket === 'done' ? 'done' : 'todo',
  color: '#6366f1',
  sortOrder,
  isDefault: sortOrder === 0,
  createdAt: '',
});
vi.mock('./useStatuses', () => ({
  useProjectStatuses: () => ({
    isPending: false,
    isError: false,
    data: [status('9', 'To do', 0), status('11', 'Done', 1, 'done')],
  }),
  useCreateStatus: () => mutation,
  useUpdateStatus: () => mutation,
  useReorderStatuses: () => mutation,
  useDeleteStatus: () => mutation,
}));

const apiTask = (
  id: string,
  title: string,
  statusId: string,
  extra: Record<string, unknown> = {}
) => ({
  id,
  projectId: '2',
  statusId,
  title,
  status: 'todo',
  priority: 'medium',
  identifier: `T-${id}`,
  dueDate: '',
  subtaskCount: 0,
  ...extra,
});
const tasks = vi.hoisted(() => ({ data: [] as unknown[] }));
vi.mock('../tasks/useTasks', () => ({
  useTasks: () => ({ isLoading: false, isError: false, data: tasks.data }),
}));

const renderBoard = () =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ProjectBoard />
    </QueryClientProvider>
  );

const cardIds = (): string[] =>
  [...document.querySelectorAll<HTMLElement>('[data-board-card]')].map(
    (el) => el.dataset.boardCard ?? ''
  );

const openSettings = (): HTMLElement => {
  fireEvent.click(screen.getByRole('button', { name: /open board settings/i }));
  return screen.getByRole('dialog', { name: /board settings/i });
};

const stored = () => accountViews.get('board:1:2');

beforeAll(async () => {
  await initTestI18n();
});

beforeEach(() => {
  localStorage.clear();
  accountViews.clear();
  router.set({});
  projectFields.data = [];
  tasks.data = [
    apiTask('1', 'Payment plan tracker', '9', { labels: ['7', '8'], cycleId: '4' }),
    apiTask('2', 'Document vault', '9', { labels: ['8'], milestoneId: '5', estimatedHours: 2 }),
    apiTask('3', 'Advisor chat', '9'),
    // Half a day, not one: a card closed exactly a day ago is already past the
    // one-day window by the time the board reads the clock.
    apiTask('4', 'Closed this morning', '11', { status: 'done', completedAt: daysAgo(0.5) }),
    apiTask('5', 'Closed ten days ago', '11', { status: 'done', completedAt: daysAgo(10) }),
    apiTask('6', 'Closed last month', '11', { status: 'done', completedAt: daysAgo(40) }),
  ];
});

describe('Board view settings', () => {
  it('measure board', () => {
    tasks.data = Array.from({length: 400}, (_, i) => apiTask(String(i+1), `Card ${i}`, '9', {labels: ['7']}));
    for (let i=0;i<4;i++){
      const client = new QueryClient();
      const start = performance.now();
      const view = render(<QueryClientProvider client={client}><ProjectBoard /></QueryClientProvider>);
      const elapsed = performance.now()-start;
      expect(cardIds()).toHaveLength(400);
      console.log('board mount ms', elapsed, 'label observers', client.getQueryCache().find({queryKey:['labels']})?.getObserversCount());
      view.unmount();
      client.clear();
    }
  });
  it('keeps unassigned and missing-status cards in first-column order when revealing old work', () => {
    tasks.data = [
      apiTask('1', 'Unassigned', '', { sortOrder: 3 }),
      apiTask('2', 'Removed column', '99', { sortOrder: 1 }),
      apiTask('3', 'To do', '9', { sortOrder: 2 }),
      apiTask('4', 'Recently closed', '11', {
        status: 'done',
        completedAt: daysAgo(1),
        sortOrder: 2,
      }),
      apiTask('5', 'Old work', '11', {
        status: 'done',
        completedAt: daysAgo(40),
        sortOrder: 1,
      }),
    ];
    renderBoard();
    expect(cardIds()).toEqual(['2', '3', '1', '4']);
    fireEvent.click(screen.getByRole('button', { name: /show older/i }));
    expect(cardIds()).toEqual(['2', '3', '1', '5', '4']);
  });

  it('opens on today board: 14 days of done cards, the usual card, fixed columns', () => {
    const { container } = renderBoard();

    expect(cardIds().sort()).toEqual(['1', '2', '3', '4', '5']);
    expect(screen.getByText('T-1')).toBeTruthy();
    expect(container.querySelector('[data-card-field]')).toBeNull();
    expect(container.querySelector('[data-board-width]')?.getAttribute('data-board-width')).toBe(
      'fixed'
    );
  });

  it('hides done cards after the chosen window, or never', () => {
    renderBoard();
    const panel = openSettings();

    fireEvent.click(within(panel).getByRole('radio', { name: /after 1 day/i }));
    expect(cardIds().sort()).toEqual(['1', '2', '3', '4']);

    fireEvent.click(within(panel).getByRole('radio', { name: /never/i }));
    expect(cardIds().sort()).toEqual(['1', '2', '3', '4', '5', '6']);
    expect(stored()).toMatchObject({ hideDoneAfterDays: null });
  });

  it('turns card fields on and off for this person only', () => {
    const { container } = renderBoard();
    const panel = openSettings();

    fireEvent.click(within(panel).getByRole('switch', { name: /^key$/i }));
    fireEvent.click(within(panel).getByRole('switch', { name: /estimate/i }));
    fireEvent.click(within(panel).getByRole('switch', { name: /^cycle$/i }));

    expect(screen.queryByText('T-1')).toBeNull();
    expect(container.querySelector('[data-card-field="estimate"]')?.textContent).toBe('2h');
    expect(container.querySelector('[data-card-field="cycle"]')?.textContent).toBe('Sprint 4');
    expect(stored()).toMatchObject({ cardFields: { key: false, estimate: true, cycle: true } });
  });

  it('groups by label with a card in each of its labels, counted once per column', () => {
    renderBoard();
    const panel = openSettings();
    fireEvent.click(within(panel).getByRole('radio', { name: /^label$/i }));
    fireEvent.click(within(panel).getByRole('button', { name: /close board settings/i }));

    const column = document.querySelector<HTMLElement>('[data-board-column="9"]')!;
    const lanes = [...column.querySelectorAll('.uppercase')].map((el) => el.textContent);
    expect(lanes).toEqual(['Design·1', 'Backend·2', 'No label·1']);
    expect(within(column).getAllByText('Payment plan tracker')).toHaveLength(2);
    expect(within(column).getByText('3')).toBeTruthy();
  });

  it('groups by cycle and by milestone from the toolbar', () => {
    renderBoard();
    fireEvent.click(screen.getByRole('button', { name: /group:/i }));
    fireEvent.click(screen.getByRole('button', { name: /^cycle$/i }));
    const column = document.querySelector<HTMLElement>('[data-board-column="9"]')!;
    expect([...column.querySelectorAll('.uppercase')].map((el) => el.textContent)).toEqual([
      'Sprint 4·1',
      'No cycle·2',
    ]);

    fireEvent.click(screen.getByRole('button', { name: /group:/i }));
    fireEvent.click(screen.getByRole('button', { name: /^milestone$/i }));
    expect([...column.querySelectorAll('.uppercase')].map((el) => el.textContent)).toEqual([
      'Beta launch·1',
      'No milestone·2',
    ]);
    expect(stored()).toMatchObject({ groupBy: 'milestone' });
  });

  it('lets the columns share the width', () => {
    const { container } = renderBoard();
    fireEvent.click(within(openSettings()).getByRole('radio', { name: /flexible/i }));

    expect(container.querySelector('[data-board-width]')?.getAttribute('data-board-width')).toBe(
      'flexible'
    );
    expect(document.querySelector('[data-board-column="9"]')?.className).toContain('flex-1');
  });

  it('reads back what this person chose on this project', () => {
    accountViews.set('board:1:2', { hideDoneAfterDays: 1 });
    renderBoard();
    expect(cardIds().sort()).toEqual(['1', '2', '3', '4']);
  });

  it('draws no cards until the account says how this person set the board up', async () => {
    accountViews.set('board:1:2', { hideDoneAfterDays: 1 });
    const answer = accountViews.hold();
    renderBoard();
    expect(cardIds()).toEqual([]);

    await act(async () => answer());
    await waitFor(() => expect(cardIds().sort()).toEqual(['1', '2', '3', '4']));
  });
});

describe('Board groups with no visible cards', () => {
  const groupByFromToolbar = (name: RegExp): void => {
    fireEvent.click(screen.getByRole('button', { name: /group:/i }));
    fireEvent.click(screen.getByRole('button', { name }));
  };
  const lanesIn = (columnId: string): (string | null)[] =>
    [
      ...document.querySelectorAll(`[data-board-column="${columnId}"] [data-board-lane-header]`),
    ].map((el) => el.textContent);
  const emptyMessagesIn = (columnId: string): number =>
    within(
      document.querySelector<HTMLElement>(`[data-board-column="${columnId}"]`)!
    ).queryAllByText('Nothing here yet.').length;

  beforeEach(() => {
    tasks.data = [
      apiTask('1', 'Payment plan tracker', '9', { priority: 'high' }),
      apiTask('2', 'Document vault', '9', { priority: 'low' }),
      apiTask('3', 'Closed this morning', '11', {
        priority: 'high',
        status: 'done',
        completedAt: daysAgo(0.5),
      }),
      apiTask('4', 'Closed last month', '11', {
        priority: 'urgent',
        status: 'done',
        completedAt: daysAgo(40),
      }),
    ];
  });

  it('leaves out a group with no card in any column', () => {
    renderBoard();
    groupByFromToolbar(/^priority$/i);
    expect(lanesIn('9')).toEqual(['High·1', 'Low·1']);
  });

  it('keeps one header line, with no box, where only this column is empty', () => {
    renderBoard();
    groupByFromToolbar(/^priority$/i);
    expect(lanesIn('11')).toEqual(['High·1', 'Low·0']);
    const empty = document.querySelectorAll('[data-board-column="11"] [data-board-lane]')[1];
    expect(empty?.children).toHaveLength(1);
  });

  it('brings a group back when the older Done cards that fill it are shown', () => {
    renderBoard();
    groupByFromToolbar(/^priority$/i);
    fireEvent.click(screen.getByRole('button', { name: /show older/i }));
    expect(lanesIn('11')).toEqual(['Urgent·1', 'High·1', 'Low·0']);
    expect(lanesIn('9')).toEqual(['Urgent·0', 'High·1', 'Low·1']);
  });

  it('shows only header lines in a column whose groups are all empty', () => {
    tasks.data = tasks.data.slice(0, 2);
    renderBoard();
    groupByFromToolbar(/^priority$/i);
    expect(lanesIn('11')).toEqual(['High·0', 'Low·0']);
    expect(emptyMessagesIn('11')).toBe(0);
  });

  it('counts only the cards the filters leave', () => {
    router.set({ filter: { priorities: ['low'] } });
    renderBoard();
    groupByFromToolbar(/^priority$/i);
    expect(lanesIn('9')).toEqual(['Low·1']);
    expect(lanesIn('11')).toEqual(['Low·0']);
  });

  it('ignores cards in columns the status filter hides', () => {
    router.set({ filter: { statuses: ['11'] } });
    renderBoard();
    groupByFromToolbar(/^priority$/i);
    expect(lanesIn('11')).toEqual(['High·1']);
  });

  it('says what an ungrouped board says when the filters match nothing', () => {
    router.set({ filter: { priorities: ['no_priority'] } });
    renderBoard();
    expect(emptyMessagesIn('9')).toBe(1);
    groupByFromToolbar(/^priority$/i);
    expect(screen.getByText('0 of 4 tasks visible')).toBeTruthy();
    expect(lanesIn('9')).toEqual([]);
    expect(emptyMessagesIn('9')).toBe(1);
  });

  it.each([
    [/^due window$/i, ['No due date·2']],
    [/^assignee$/i, ['Unassigned·2']],
    [/^epic$/i, ['No epic·2']],
    [/^label$/i, ['No label·2']],
    [/^cycle$/i, ['No cycle·2']],
    [/^milestone$/i, ['No milestone·2']],
  ])('draws only the groups in use when grouped by %s', (name, lanes) => {
    renderBoard();
    groupByFromToolbar(name);
    expect(lanesIn('9')).toEqual(lanes);
  });

  it('draws only the options in use when grouped by a custom field', () => {
    projectFields.data = [
      {
        id: '3',
        name: 'Stage',
        type: 'select',
        options: [
          { id: 'a', label: 'Design' },
          { id: 'b', label: 'Build' },
        ],
      },
    ];
    renderBoard();
    groupByFromToolbar(/^stage$/i);
    expect(lanesIn('9')).toEqual(['No value·2']);
  });
});
