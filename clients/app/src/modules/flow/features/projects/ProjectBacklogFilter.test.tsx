// @vitest-environment happy-dom
import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createInstance } from 'i18next';
import { I18nextProvider, initReactI18next } from 'react-i18next';
import { errAsync, okAsync } from 'neverthrow';
import en from '../../locales/en/flow.json';
import enToasts from '../../locales/en/flowToasts.json';

// The Backlog with its real hooks, dialog and English texts. Only the network,
// the router and the filter state are replaced.

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children: React.ReactNode }) => <a>{children}</a>,
  useParams: () => ({ projectId: 'p1' }),
  useNavigate: () => vi.fn(),
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
const toast = vi.hoisted(() => ({ error: vi.fn(), success: vi.fn() }));
vi.mock('sonner', () => ({ toast }));

const filter = vi.hoisted(() => ({ ids: null as ReadonlySet<string> | null }));
vi.mock('./useProjectTaskFilters', () => ({
  useProjectTaskFilters: () => ({
    state: {},
    fields: [],
    people: [],
    currentUserId: null,
    matchingIds: filter.ids,
  }),
}));
vi.mock('../../shared/filters/FilterBar', () => ({ default: () => null }));
vi.mock('./ProjectViewTabs', () => ({ default: () => null }));
vi.mock('../../shared/components/TaskRow', () => ({
  default: ({ task }: { task: { id: string; title: string } }) => (
    <button type="button" data-testid={`row-${task.id}`}>
      {task.title}
    </button>
  ),
}));
vi.mock('../../shared/lib/useProjectRealtime', () => ({ useProjectRealtime: () => undefined }));
vi.mock('../../shared/lib/currentUser', () => ({
  useCanEditTask: () => true,
  useCanCreateTask: () => true,
}));
vi.mock('../projects-v2/useAllProjects', () => ({ useProject: () => ({ data: undefined }) }));
vi.mock('./useCurrentProject', () => ({
  useCurrentProject: () => ({
    project: { id: 'p1', name: 'Web', color: 'var(--accent)' },
    isLoading: false,
    loadFailed: false,
    refetch: vi.fn(),
  }),
}));
vi.mock('./useStatuses', () => ({ useProjectStatuses: () => ({ data: [] }) }));

const api = vi.hoisted(() => ({
  getTasks: vi.fn(),
  getCycles: vi.fn(),
  getCycleCapacity: vi.fn(),
  getUnfinishedCycleTasks: vi.fn(),
  completeCycle: vi.fn(),
  moveCycleTask: vi.fn(),
}));
vi.mock('../../shared/services/flowApi', () => ({ flowApi: api }));

import ProjectBacklog from './ProjectBacklog';

const i18n = createInstance();
void i18n.use(initReactI18next).init({
  lng: 'en',
  resources: { en: { translation: { flow: en, flowToasts: enToasts } } },
  interpolation: { escapeValue: false },
});

const apiTask = (id: string, patch: Record<string, unknown> = {}) => ({
  id,
  projectId: 'p1',
  title: `Task ${id}`,
  status: 'todo',
  priority: 'medium',
  createdAt: `2026-11-0${id}T00:00:00Z`,
  ...patch,
});

const unfinished = (...ids: string[]) => ids.map((id) => ({ taskId: id, title: `Task ${id}` }));

const listOf = (tasks: object[]) => okAsync({ tasks, pagination: { total: tasks.length } });

const undecided = (count: number) =>
  errAsync({
    status: 409,
    code: 'CONFLICT',
    message: 'no decision',
    body: JSON.stringify({ code: 'cycle_tasks_undecided', missing_count: count }),
  });

function show() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <I18nextProvider i18n={i18n}>
        <ProjectBacklog />
      </I18nextProvider>
    </QueryClientProvider>
  );
}

const sprint = () => screen.findByRole('region', { name: 'Sprint 4' });

async function openDialog(): Promise<HTMLElement> {
  fireEvent.click(within(await sprint()).getByRole('button', { name: 'Complete cycle' }));
  return screen.findByRole('dialog');
}

const confirm = (dialog: HTMLElement) =>
  within(dialog).getByRole('button', { name: 'Complete cycle' });

beforeEach(() => {
  vi.clearAllMocks();
  filter.ids = null;
  api.getCycles.mockReturnValue(
    okAsync({
      cycles: [
        {
          id: 'active',
          name: 'Sprint 4',
          status: 'active',
          startDate: '2026-11-23',
          endDate: '2026-12-04',
          scope: 4,
          completed: 1,
          totals: { backlog: 2, active: 1, done: 1 },
          estimateMinutes: 570,
        },
        { id: 'next', name: 'Sprint 5', status: 'upcoming', startDate: '2026-12-07', endDate: '' },
      ],
    })
  );
  api.getTasks.mockReturnValue(
    listOf([
      apiTask('1', { cycleId: 'active', planRank: '1024', effortMinutes: 60 }),
      apiTask('2', { cycleId: 'active', planRank: '2048', effortMinutes: 210 }),
      apiTask('3', {
        cycleId: 'active',
        planRank: '3072',
        effortMinutes: 300,
        status: 'in_progress',
      }),
      apiTask('4', { cycleId: 'active', planRank: '4096', status: 'done' }),
    ])
  );
  api.getCycleCapacity.mockReturnValue(
    okAsync({ leaveApplied: true, members: [{ userId: '7', name: 'Rana', availableMinutes: 600 }] })
  );
  api.getUnfinishedCycleTasks.mockReturnValue(listOf(unfinished('1', '2', '3')));
  api.completeCycle.mockReturnValue(okAsync({ cycle: {} }));
  api.moveCycleTask.mockReturnValue(okAsync({}));
});

describe('Backlog with a filter on', () => {
  it('lists in the dialog the unfinished tasks the filter hides', async () => {
    filter.ids = new Set(['1']);
    show();
    expect(within(await sprint()).queryByTestId('row-2')).not.toBeInTheDocument();
    const dialog = await openDialog();
    for (const title of ['Task 1', 'Task 2', 'Task 3']) {
      expect(await within(dialog).findByText(title)).toBeInTheDocument();
    }
    fireEvent.click(confirm(dialog));
    await waitFor(() => expect(api.completeCycle).toHaveBeenCalled());
    expect(api.completeCycle).toHaveBeenCalledWith(
      'active',
      ['1', '2', '3'].map((taskId) => ({ taskId, decision: 'move', toCycleId: 'next' }))
    );
  });

  it('never says every task is finished when the filter hides them all', async () => {
    filter.ids = new Set();
    show();
    const region = await sprint();
    expect(await within(region).findByText('No task here matches the filter.')).toBeInTheDocument();
    const dialog = await openDialog();
    expect(
      await within(dialog).findByText('3 tasks are not finished. Choose where each one goes.')
    ).toBeInTheDocument();
    expect(within(dialog).queryByText('Every task is finished.')).not.toBeInTheDocument();
  });

  it('keeps the committed hours, their colour and the totals, and says what is shown', async () => {
    const read = async () => {
      const region = await sprint();
      await within(region).findByText('9.5h committed of 10h available');
      return {
        tone: region.querySelector('[data-capacity-tone]')?.getAttribute('data-capacity-tone'),
        totals: ['To do: 2', 'In progress: 1', 'Done: 1'].map(
          (text) => within(region).queryByText(text) !== null
        ),
      };
    };
    const all = show();
    const unfiltered = await read();
    expect(unfiltered).toEqual({ tone: 'warn', totals: [true, true, true] });
    expect(within(await sprint()).getByText('4 tasks')).toBeInTheDocument();
    all.unmount();

    filter.ids = new Set(['1']);
    show();
    expect(await read()).toEqual(unfiltered);
    expect(within(await sprint()).getByText('Showing 1 of 4 tasks')).toBeInTheDocument();
  });

  it('places a moved task next to its visible neighbour', async () => {
    filter.ids = new Set(['1', '3']);
    show();
    const region = await sprint();
    fireEvent.keyDown(await within(region).findByTestId('row-3'), { key: 'ArrowUp', altKey: true });
    await waitFor(() => expect(api.moveCycleTask).toHaveBeenCalled());
    expect(api.moveCycleTask).toHaveBeenCalledWith(
      expect.objectContaining({ taskId: '3', cycleId: 'active', beforeTaskId: '1' })
    );
  });
});

describe('Completing a cycle', () => {
  it('says it is loading the unfinished tasks', async () => {
    api.getUnfinishedCycleTasks.mockReturnValue(new Promise(() => undefined));
    show();
    const dialog = await openDialog();
    expect(within(dialog).getByText('Loading the unfinished tasks…')).toBeInTheDocument();
    expect(confirm(dialog)).toBeDisabled();
  });

  it('keeps the choices and names the added tasks when the server refuses', async () => {
    const user = userEvent.setup();
    show();
    const dialog = await openDialog();
    await user.click(await within(dialog).findByRole('button', { name: /Where Task 1 goes/ }));
    await user.click(await screen.findByRole('menuitem', { name: 'Cancel task' }));

    api.completeCycle.mockReturnValueOnce(undecided(1));
    api.getUnfinishedCycleTasks.mockReturnValue(listOf(unfinished('1', '2', '3', '9')));
    await user.click(confirm(dialog));

    expect(
      await within(dialog).findByText(
        '1 task was added to this cycle after you opened this window. Check where it goes, then complete the cycle.'
      )
    ).toBeInTheDocument();
    expect(within(dialog).getByText('Task 9')).toBeInTheDocument();
    expect(toast.error).not.toHaveBeenCalled();

    await user.click(confirm(dialog));
    await waitFor(() => expect(api.completeCycle).toHaveBeenCalledTimes(2));
    expect(api.completeCycle.mock.lastCall?.[1]).toEqual([
      { taskId: '1', decision: 'cancel' },
      { taskId: '2', decision: 'move', toCycleId: 'next' },
      { taskId: '3', decision: 'move', toCycleId: 'next' },
      { taskId: '9', decision: 'move', toCycleId: 'next' },
    ]);
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
  });

  it('reloads the list when a task was finished in the meantime', async () => {
    show();
    const dialog = await openDialog();
    await within(dialog).findByText('Task 3');
    api.completeCycle.mockReturnValueOnce(
      errAsync({
        status: 400,
        code: 'UNKNOWN',
        message: 'not an unfinished task',
        body: JSON.stringify({ code: 'cycle_decision_outdated' }),
      })
    );
    api.getUnfinishedCycleTasks.mockReturnValue(listOf(unfinished('1', '2')));
    fireEvent.click(confirm(dialog));
    expect(
      await within(dialog).findByText(
        'This cycle changed after you opened this window. Check the list, then complete the cycle.'
      )
    ).toBeInTheDocument();
    expect(within(dialog).queryByText('Task 3')).not.toBeInTheDocument();
  });

  it.each([400, 409])('reports any other refusal (%i) as a failure', async (status) => {
    show();
    const dialog = await openDialog();
    await within(dialog).findByText('Task 3');
    api.completeCycle.mockReturnValueOnce(
      errAsync({ status, code: 'UNKNOWN', message: 'refused', body: '{}' })
    );
    fireEvent.click(confirm(dialog));
    await waitFor(() => expect(toast.error).toHaveBeenCalledWith('Failed to complete cycle'));
    expect(within(dialog).queryByText(/^This cycle changed/)).not.toBeInTheDocument();
  });

  it('marks subtasks and archived tasks, and keeps archived ones out of the next cycle', async () => {
    api.getUnfinishedCycleTasks.mockReturnValue(
      listOf([
        { taskId: '6', title: 'Write the test', parentTitle: 'Task 1' },
        { taskId: '7', title: 'Old idea', archived: true },
      ])
    );
    show();
    const dialog = await openDialog();
    expect(await within(dialog).findByText('Subtask of Task 1')).toBeInTheDocument();
    expect(within(dialog).getByText('Archived')).toBeInTheDocument();
    fireEvent.click(confirm(dialog));
    await waitFor(() => expect(api.completeCycle).toHaveBeenCalled());
    expect(api.completeCycle).toHaveBeenCalledWith('active', [
      { taskId: '6', decision: 'move', toCycleId: 'next' },
      { taskId: '7', decision: 'backlog' },
    ]);
  });

  it('cannot be confirmed while the list could not be read', async () => {
    api.getUnfinishedCycleTasks.mockReturnValue(
      errAsync({ status: 500, code: 'SERVER_ERROR', message: 'down' })
    );
    show();
    const dialog = await openDialog();
    const retry = await within(dialog).findByRole('button', { name: en.loadFailed.retry });
    expect(confirm(dialog)).toBeDisabled();
    expect(within(dialog).queryByText('Every task is finished.')).not.toBeInTheDocument();
    api.getUnfinishedCycleTasks.mockReturnValue(listOf([]));
    fireEvent.click(retry);
    expect(await within(dialog).findByText('Every task is finished.')).toBeInTheDocument();
    expect(confirm(dialog)).toBeEnabled();
  });
});
