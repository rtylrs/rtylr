import path from 'node:path';
import React from 'react';
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';
import { initTestI18n } from '../testing/i18n';
import { useUserStore } from '../stores/userStore';
import { useFlowStore } from '../stores/flowStore';
import QuickCreate from './QuickCreate';
import { chooseFlowOption, flowSelectTrigger } from '../../../../../test/flowSelect';
import { toast } from 'sonner';
import type { ApiField, ApiStatus } from '../services/flowApi';

const mocks = vi.hoisted(() => ({
  navigate: vi.fn(),
  create: vi.fn(),
  upload: vi.fn(),
  attach: vi.fn(),
  currentProjectId: undefined as string | undefined,
  recycled: false,
  labels: [] as Array<{ id: number; name: string; color?: string }>,
  statuses: [] as ApiStatus[],
  milestones: [] as Array<{ id: string; name: string }>,
  cycles: [] as Array<{ id: string; name: string; status: string }>,
  developer: false,
  fields: [] as ApiField[],
  templates: [] as Array<{ id: string; projectId: string; taskType: string; body: string }>,
}));
vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => mocks.navigate,
  useParams: () => ({ projectId: mocks.currentProjectId }),
  useRouterState: ({
    select,
  }: {
    select: (state: { location: { pathname: string } }) => unknown;
  }) => select({ location: { pathname: '/flow/my-issues' } }),
}));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock('../../features/projects/useProjects', () => ({
  useProjects: () => ({ data: undefined }),
}));
vi.mock('../../features/projects-v2/useAllProjects', () => ({
  useProject: () => ({ data: mocks.recycled ? { archivedAt: '2026-12-17T09:00:00Z' } : undefined }),
}));
vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  uploadAsset: mocks.upload,
}));
vi.mock('../hooks/queries/useSignedAssetUrl', () => ({
  useResolveAssetUrl: () => vi.fn(),
}));
vi.mock('../../features/tasks/useTasks', () => ({
  useAddAttachment: () => ({ mutateAsync: mocks.attach }),
  useCreateTask: () => ({ mutateAsync: mocks.create, isPending: false }),
}));
vi.mock('../../features/tasks/useLabels', () => ({
  useLabels: () => ({ data: mocks.labels }),
  useCreateLabel: () => ({ mutate: vi.fn(), isPending: false }),
}));
vi.mock('../../features/milestones/useMilestones', () => ({
  useMilestones: (projectId: string) => ({ data: projectId ? mocks.milestones : undefined }),
}));
vi.mock('../../features/tasks/useTaskTemplates', () => ({
  useTaskTemplates: (projectId?: string) => ({ data: projectId ? mocks.templates : undefined }),
}));
vi.mock('../../features/projects-v2/useDeveloperMode', () => ({
  useIsDeveloperProject: (projectId?: string) => Boolean(projectId) && mocks.developer,
  useProjectPointsScale: () => 'fibonacci',
}));
vi.mock('../../features/cycles/useCycles', () => ({
  useCycles: (projectId?: string) => ({ data: projectId ? mocks.cycles : undefined }),
}));
vi.mock('../../features/projects/useFields', () => ({
  useProjectFields: (projectId: string) => ({ data: projectId ? mocks.fields : undefined }),
}));
vi.mock('../../features/projects/useProjectMembers', () => ({
  useProjectMembers: () => ({ data: [] }),
}));
vi.mock('../../features/projects/useStatuses', () => ({
  useProjectStatuses: (projectId: string) => ({ data: projectId ? mocks.statuses : undefined }),
}));

const status = (id: string, name: string, sortOrder: number, isDefault = false): ApiStatus => ({
  id,
  projectId: '12',
  name,
  bucket: 'active',
  legacyStatus: 'in_progress',
  color: '#8b5cf6',
  sortOrder,
  isDefault,
  createdAt: '',
});

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18n();
  mocks.currentProjectId = undefined;
  mocks.recycled = false;
  mocks.labels = [];
  mocks.milestones = [];
  mocks.cycles = [];
  mocks.developer = false;
  mocks.fields = [];
  mocks.templates = [];
  mocks.statuses = [status('3', 'To Do', 10, true), status('4', 'Doing', 20)];
  mocks.create.mockResolvedValue({
    task: { id: '101', identifier: 'FLOW-101', title: 'Ship the thing' },
  });
  useUserStore.setState({
    user: {
      id: 7,
      fullName: 'Ada Lovelace',
      email: 'ada@example.test',
      effectiveAccess: createEffectiveAccess('flow', { isOwner: true }),
    },
  });
  useFlowStore.setState({
    quickCreateOpen: true,
    quickCreateColumnId: undefined,
    quickCreateCycleId: undefined,
    projects: [],
  });
});
// Radix opens a dropdown on pointerdown, not click.
function openLabelPicker() {
  fireEvent.pointerDown(screen.getByRole('button', { name: 'Add or remove labels' }), {
    button: 0,
    ctrlKey: false,
  });
}

function fillTitle() {
  fireEvent.change(screen.getByPlaceholderText('Task name'), {
    target: { value: 'Ship the thing' },
  });
}
function create() {
  fireEvent.click(screen.getByRole('button', { name: 'Create task', exact: true }));
}

describe('Quick task creation in Portal', () => {
  it('uploads only retained files after a successful create and uses the new id', async () => {
    mocks.create.mockRejectedValueOnce(new Error('offline'));
    mocks.upload.mockResolvedValue({ url: '/proof', mime: 'image/png', size: 3 });
    render(<QuickCreate />);
    const input = document.querySelector('input[type="file"]');
    if (!input) throw new Error('Missing attachment picker');
    const proof = new File(['png'], 'proof.png', { type: 'image/png' });
    fireEvent.change(input, { target: { files: [proof, new File(['x'], 'remove.txt')] } });
    fireEvent.click(screen.getByRole('button', { name: /remove.txt/ }));
    fillTitle();
    create();
    await waitFor(() => expect(screen.getByRole('button', { name: 'Create task' })).toBeEnabled());
    expect(mocks.upload).not.toHaveBeenCalled();
    create();
    await waitFor(() =>
      expect(mocks.attach).toHaveBeenCalledWith({
        taskId: '101',
        name: 'proof.png',
        url: '/proof',
        mime: 'image/png',
        size: 3,
      })
    );
    expect(mocks.upload).toHaveBeenCalledTimes(1);
    expect(mocks.upload).toHaveBeenCalledWith(proof);
  });

  it('does not leave a saved task ready to submit again on attachment failure', async () => {
    mocks.upload.mockRejectedValueOnce(new TypeError('offline'));
    render(<QuickCreate />);
    const input = document.querySelector('input[type="file"]');
    if (!input) throw new Error('Missing attachment picker');
    fireEvent.change(input, { target: { files: [new File(['x'], 'offline.txt')] } });
    fillTitle();
    create();
    await waitFor(() =>
      expect(toast.error).toHaveBeenCalledWith(expect.stringContaining('offline.txt'))
    );
    expect(mocks.create).toHaveBeenCalledTimes(1);
    expect(useFlowStore.getState().quickCreateOpen).toBe(false);
  });

  it('keeps what was typed when the open project turns out to be in the recycle bin', async () => {
    mocks.currentProjectId = '12';
    const { rerender } = render(<QuickCreate />);
    fillTitle();
    mocks.recycled = true;
    rerender(<QuickCreate />);
    expect(screen.getByPlaceholderText('Task name')).toHaveValue('Ship the thing');
    create();
    await waitFor(() => expect(mocks.create).toHaveBeenCalledOnce());
    expect(mocks.create.mock.calls[0][0].projectId).toBeUndefined();
  });

  it.each([
    [false, '12'],
    [true, undefined],
  ])(
    'opened from a project page (in the recycle bin: %s) it starts in %s',
    async (recycled, id) => {
      mocks.currentProjectId = '12';
      mocks.recycled = recycled;
      render(<QuickCreate />);
      fillTitle();
      create();
      await waitFor(() => expect(mocks.create).toHaveBeenCalledOnce());
      expect(mocks.create.mock.calls[0][0].projectId).toBe(id);
    }
  );

  it('restores focus to the command button when the originating action disappears', async () => {
    useFlowStore.setState({ quickCreateOpen: false });
    const user = userEvent.setup();
    function Launcher() {
      const open = useFlowStore((state) => state.quickCreateOpen);
      return (
        <>
          <button data-portal-command-trigger>Search Portal</button>
          {!open && (
            <button onClick={() => useFlowStore.getState().setQuickCreateOpen(true)}>
              Open creation
            </button>
          )}
          <QuickCreate />
        </>
      );
    }
    render(<Launcher />);
    await user.click(screen.getByRole('button', { name: 'Open creation' }));
    await waitFor(() => expect(screen.getByPlaceholderText('Task name')).toHaveFocus());
    await user.keyboard('{Escape}');
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Search Portal' })).toHaveFocus()
    );
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  it('creates personal tasks even when no projects or labels exist', async () => {
    render(<QuickCreate />);
    fillTitle();
    create();
    await waitFor(() => expect(useFlowStore.getState().quickCreateOpen).toBe(false));
    expect(mocks.create).toHaveBeenCalledWith(
      expect.objectContaining({
        title: 'Ship the thing',
        projectId: undefined,
        labels: undefined,
        assigneeId: '7',
      })
    );
    expect(mocks.navigate).toHaveBeenCalledWith(
      expect.objectContaining({ to: '.', search: expect.any(Function) })
    );
  });
  it('keeps labels optional when the business has labels', async () => {
    mocks.labels = [
      { id: 1, name: 'Bug' },
      { id: 2, name: 'Feature' },
    ];
    render(<QuickCreate />);
    expect(screen.getByRole('button', { name: 'Add or remove labels' })).toBeInTheDocument();
    fillTitle();
    create();
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(expect.objectContaining({ labels: undefined }))
    );
  });
  it('sends the labels ticked in the picker and the current project', async () => {
    mocks.currentProjectId = '12';
    mocks.labels = [
      { id: 8, name: 'Feature' },
      { id: 9, name: 'Bug' },
    ];
    render(<QuickCreate />);
    fillTitle();
    openLabelPicker();
    // The shared LabelPicker stays open, so several labels go in one opening.
    fireEvent.click(await screen.findByRole('menuitemcheckbox', { name: 'Feature' }));
    fireEvent.click(screen.getByRole('menuitemcheckbox', { name: 'Bug' }));
    // The open menu hides the rest of the dialog from the accessibility tree.
    expect(
      screen.getByRole('button', { name: 'Remove Feature', hidden: true })
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Create task', exact: true, hidden: true }));
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ projectId: '12', labels: ['8', '9'] })
      )
    );
  });
  it('closes only the label picker on Escape, not the New task dialog', async () => {
    render(<QuickCreate />);
    openLabelPicker();
    const search = await screen.findByRole('textbox', { name: 'Search labels' });
    fireEvent.keyDown(search, { key: 'Escape' });
    await waitFor(() =>
      expect(screen.queryByRole('textbox', { name: 'Search labels' })).toBeNull()
    );
    expect(useFlowStore.getState().quickCreateOpen).toBe(true);
    expect(screen.getByRole('dialog')).toBeInTheDocument();
  });
  it('keeps an in-progress draft when the project list refreshes', () => {
    render(<QuickCreate />);
    fillTitle();
    act(() => useFlowStore.setState({ projects: [] }));
    expect(screen.getByPlaceholderText('Task name')).toHaveValue('Ship the thing');
  });
  it('requires a title and write access', () => {
    useUserStore.setState({
      user: {
        id: 7,
        effectiveAccess: createEffectiveAccess('flow', { permissions: ['flow:tasks:view'] }),
      },
    });
    render(<QuickCreate />);
    expect(screen.getByRole('button', { name: 'Create task', exact: true })).toBeDisabled();
    fillTitle();
    create();
    expect(mocks.create).not.toHaveBeenCalled();
  });
  it('keeps the dialog open when creation fails', async () => {
    mocks.create.mockRejectedValue(new Error('Unavailable'));
    render(<QuickCreate />);
    fillTitle();
    create();
    await waitFor(() => expect(mocks.create).toHaveBeenCalled());
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('Task name')).toHaveValue('Ship the thing');
  });
  it('does not open a read-only detail drawer for a write-only member', async () => {
    useUserStore.setState({
      user: {
        id: 7,
        effectiveAccess: createEffectiveAccess('flow', { permissions: ['flow:tasks:create'] }),
      },
    });
    render(<QuickCreate />);
    fillTitle();
    create();
    await waitFor(() => expect(useFlowStore.getState().quickCreateOpen).toBe(false));
    expect(mocks.navigate).not.toHaveBeenCalled();
  });
  it('starts on the project default status and sends the chosen one as the column', async () => {
    mocks.currentProjectId = '12';
    render(<QuickCreate />);
    expect(flowSelectTrigger('Status')).toHaveAccessibleName('Status: To Do');
    await chooseFlowOption('Status', 'Doing');
    fillTitle();
    create();
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ projectId: '12', sectionId: '4' })
      )
    );
  });
  it('files the new task under the milestone picked for its project', async () => {
    mocks.currentProjectId = '12';
    mocks.milestones = [{ id: '30', name: 'Phase one live' }];
    render(<QuickCreate />);
    await chooseFlowOption('Milestone', 'Phase one live');
    fillTitle();
    create();
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ projectId: '12', milestoneId: '30' })
      )
    );
  });
  it('files a task created from a Backlog section into that cycle', async () => {
    mocks.currentProjectId = '12';
    mocks.cycles = [{ id: '55', name: 'Sprint 4', status: 'upcoming' }];
    useFlowStore.setState({ quickCreateCycleId: '55' });
    render(<QuickCreate />);
    fillTitle();
    create();
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ projectId: '12', cycleId: '55' })
      )
    );
  });
  it('files the new task under the cycle picked for its project', async () => {
    mocks.currentProjectId = '12';
    mocks.cycles = [
      { id: '55', name: 'Sprint 4', status: 'active' },
      { id: '54', name: 'Sprint 3', status: 'completed' },
    ];
    render(<QuickCreate />);
    expect(screen.queryByText('Sprint 3')).not.toBeInTheDocument();
    await chooseFlowOption('Cycle', 'Sprint 4');
    fillTitle();
    create();
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ projectId: '12', cycleId: '55' })
      )
    );
  });
  it('sends story points picked for a developer project (T-381)', async () => {
    mocks.currentProjectId = '12';
    mocks.developer = true;
    render(<QuickCreate />);
    await chooseFlowOption('Points', '8');
    fillTitle();
    create();
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ projectId: '12', storyPoints: 8 })
      )
    );
  });
  it('offers no points field outside developer projects', () => {
    mocks.currentProjectId = '12';
    render(<QuickCreate />);
    expect(screen.queryByRole('button', { name: /^Points(:|$)/ })).toBeNull();
  });
  it('offers no milestone field when the project has none', () => {
    mocks.currentProjectId = '12';
    render(<QuickCreate />);
    expect(screen.queryByRole('button', { name: /^Milestone(:|$)/ })).toBeNull();
  });
  it('lands a task created from a board column in that column', async () => {
    mocks.currentProjectId = '12';
    useFlowStore.setState({ quickCreateColumnId: '4' });
    render(<QuickCreate />);
    expect(flowSelectTrigger('Status')).toHaveAccessibleName('Status: Doing');
    fillTitle();
    create();
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(expect.objectContaining({ sectionId: '4' }))
    );
  });
  it('shows no status field for a personal task', () => {
    render(<QuickCreate />);
    expect(screen.queryByRole('button', { name: /^Status/ })).toBeNull();
  });

  it('blocks create while a required custom field is empty and names it', async () => {
    mocks.currentProjectId = '12';
    mocks.fields = [field({ id: '5', name: 'Severity', type: 'select', required: true })];
    render(<QuickCreate />);
    fillTitle();
    create();
    await waitFor(() =>
      expect(toast.error).toHaveBeenCalledWith('Fill in the required fields first: Severity')
    );
    expect(screen.getByRole('alert')).toHaveTextContent('This field is required.');
    expect(mocks.create).not.toHaveBeenCalled();

    await chooseFlowOption('Severity', 'High');
    create();
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ fieldValues: [{ fieldId: '5', value: 'o2' }] })
      )
    );
  });
  it('starts a custom field on its default and sends it', async () => {
    mocks.currentProjectId = '12';
    mocks.fields = [
      field({ id: '6', name: 'Team', type: 'select', required: true, defaultValue: 'o1' }),
    ];
    render(<QuickCreate />);
    expect(flowSelectTrigger('Team')).toHaveAccessibleName('Team: Low');
    fillTitle();
    create();
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ fieldValues: [{ fieldId: '6', value: 'o1' }] })
      )
    );
  });
  it('creates a chore with the picked type (T-380)', async () => {
    mocks.currentProjectId = '12';
    render(<QuickCreate />);
    await chooseFlowOption('Type', 'Chore');
    fillTitle();
    create();
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ projectId: '12', taskType: 'chore' })
      )
    );
  });
  it('fills a bug with the built-in template', async () => {
    mocks.currentProjectId = '12';
    render(<QuickCreate />);
    await chooseFlowOption('Type', 'Bug');
    expect(description().value).toContain('Steps to reproduce');
  });
  it("prefers the project's own template", async () => {
    mocks.currentProjectId = '12';
    mocks.templates = [{ id: '1', projectId: '12', taskType: 'bug', body: '## IH bug format' }];
    render(<QuickCreate />);
    await chooseFlowOption('Type', 'Bug');
    expect(description().value).toBe('## IH bug format');
  });
  it('swaps an untouched template for the next type, which may have none', async () => {
    mocks.currentProjectId = '12';
    mocks.templates = [{ id: '2', projectId: '12', taskType: 'task', body: '## Task notes' }];
    render(<QuickCreate />);
    expect(description().value).toBe('## Task notes');
    await chooseFlowOption('Type', 'Feature');
    expect(description().value).toBe('');
  });
  it('keeps a description the user wrote when the type changes', async () => {
    mocks.currentProjectId = '12';
    render(<QuickCreate />);
    fireEvent.change(description(), { target: { value: 'My own notes' } });
    await chooseFlowOption('Type', 'Bug');
    expect(description().value).toBe('My own notes');
  });
});

describe('Create more (T-387)', () => {
  // The choice is kept per business, and tenant storage reads the business
  // from the token cookie, so the tests need one.
  const payload = btoa(JSON.stringify({ business_id: 7 })).replace(/=+$/, '');
  beforeEach(() => {
    window.sessionStorage.clear();
    document.cookie = `token=h.${payload}.s; path=/`;
  });
  afterEach(() => {
    document.cookie = 'token=; Max-Age=0; path=/';
  });

  const createMoreToggle = () => screen.getByRole('checkbox', { name: 'Create more' });

  it('is off by default, so Create closes the dialog and opens the task', async () => {
    render(<QuickCreate />);
    expect(createMoreToggle()).not.toBeChecked();
    fillTitle();
    create();
    await waitFor(() => expect(useFlowStore.getState().quickCreateOpen).toBe(false));
  });

  it('keeps the dialog open, clears the title and keeps the picks for the next task', async () => {
    mocks.currentProjectId = '12';
    render(<QuickCreate />);
    await chooseFlowOption('Status', 'Doing');
    fireEvent.click(createMoreToggle());
    fillTitle();
    create();

    await waitFor(() => expect(mocks.create).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(screen.getByPlaceholderText('Task name')).toHaveValue(''));
    expect(useFlowStore.getState().quickCreateOpen).toBe(true);
    expect(mocks.navigate).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.getByPlaceholderText('Task name')).toHaveFocus());
    expect(flowSelectTrigger('Status')).toHaveAccessibleName('Status: Doing');

    fireEvent.change(screen.getByPlaceholderText('Task name'), {
      target: { value: 'Ship the next thing' },
    });
    create();
    await waitFor(() => expect(mocks.create).toHaveBeenCalledTimes(2));
    expect(mocks.create).toHaveBeenLastCalledWith(
      expect.objectContaining({ title: 'Ship the next thing', projectId: '12', sectionId: '4' })
    );
  });

  it('puts custom fields back on their defaults for the next task', async () => {
    mocks.currentProjectId = '12';
    mocks.fields = [
      field({ id: '6', name: 'Team', type: 'select', required: true, defaultValue: 'o1' }),
    ];
    render(<QuickCreate />);
    fireEvent.click(createMoreToggle());
    await chooseFlowOption('Team', 'High');
    fillTitle();
    create();
    await waitFor(() =>
      expect(mocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ fieldValues: [{ fieldId: '6', value: 'o2' }] })
      )
    );
    await waitFor(() => expect(screen.getByPlaceholderText('Task name')).toHaveValue(''));
    expect(flowSelectTrigger('Team')).toHaveAccessibleName('Team: Low');

    fireEvent.change(screen.getByPlaceholderText('Task name'), {
      target: { value: 'Ship the next thing' },
    });
    create();
    await waitFor(() => expect(mocks.create).toHaveBeenCalledTimes(2));
    expect(mocks.create).toHaveBeenLastCalledWith(
      expect.objectContaining({ fieldValues: [{ fieldId: '6', value: 'o1' }] })
    );
  });

  it('remembers the choice for the rest of the visit', () => {
    const { unmount } = render(<QuickCreate />);
    fireEvent.click(createMoreToggle());
    expect(window.sessionStorage.getItem('flow.quickCreate.createMore:7')).toBe('1');
    unmount();
    render(<QuickCreate />);
    expect(createMoreToggle()).toBeChecked();
  });
});

function description(): HTMLTextAreaElement {
  return screen.getByPlaceholderText('What needs to be done?') as HTMLTextAreaElement;
}

function field(overrides: Partial<ApiField>): ApiField {
  return {
    id: '1',
    projectId: '12',
    name: 'Field',
    type: 'text',
    options: [
      { id: 'o1', label: 'Low', color: '#22c55e' },
      { id: 'o2', label: 'High', color: '#ef4444' },
    ],
    required: false,
    defaultValue: '',
    defaultValues: [],
    sortOrder: 0,
    valueCount: 0,
    ...overrides,
  };
}

describe('leaving the New task dialog', () => {
  const stillOpen = () => useFlowStore.getState().quickCreateOpen;
  const question = () => screen.queryByRole('dialog', { name: 'Discard what you typed?' });
  const clickOutside = async () => {
    const overlay = document.querySelector('.fixed.inset-0');
    if (!overlay) throw new Error('no overlay behind the dialog');
    await userEvent.click(overlay);
  };

  beforeEach(async () => {
    await initTestI18nFrom(path.resolve(__dirname, '../../locales'), 'en', [
      path.resolve(__dirname, '../../../../locales'),
    ]);
    useFlowStore.setState({
      projects: [{ id: '12', name: 'Menu refresh', color: '#8b5cf6' }] as ReturnType<
        typeof useFlowStore.getState
      >['projects'],
    });
  });

  it('closes at once on Escape while nothing was typed', async () => {
    render(<QuickCreate />);
    await userEvent.keyboard('{Escape}');
    expect(question()).toBeNull();
    expect(stillOpen()).toBe(false);
  });

  it.each([
    ['Escape', () => userEvent.keyboard('{Escape}')],
    ['the X', () => userEvent.click(screen.getByRole('button', { name: 'Close' }))],
    ['a click outside', clickOutside],
  ])('%s asks before it throws away a title', async (_name, leave) => {
    render(<QuickCreate />);
    await userEvent.type(screen.getByPlaceholderText('Task name'), 'Ship the thing');
    await leave();
    await waitFor(() => expect(question()).toBeInTheDocument());
    expect(stillOpen()).toBe(true);

    await userEvent.click(screen.getByRole('button', { name: 'Keep editing' }));
    await waitFor(() => expect(question()).toBeNull());
    expect(screen.getByPlaceholderText('Task name')).toHaveValue('Ship the thing');

    await leave();
    await userEvent.click(await screen.findByRole('button', { name: 'Discard' }));
    await waitFor(() => expect(stillOpen()).toBe(false));
  });

  it('asks for a typed description, not for a template', async () => {
    mocks.currentProjectId = '12';
    mocks.templates = [{ id: '2', projectId: '12', taskType: 'task', body: '## Task notes' }];
    render(<QuickCreate />);
    expect(description()).toHaveValue('## Task notes');
    await userEvent.type(description(), ' and mine');
    await userEvent.keyboard('{Escape}');
    expect(question()).toBeInTheDocument();
  });

  it('asks while a custom field is still being typed in', async () => {
    mocks.currentProjectId = '12';
    mocks.fields = [field({ id: '7', name: 'Supplier', type: 'text' })];
    render(<QuickCreate />);
    await userEvent.type(screen.getByLabelText('Supplier'), 'Cedar Bakery');
    await userEvent.keyboard('{Escape}');
    expect(question()).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Keep editing' }));
    await waitFor(() => expect(screen.getByPlaceholderText('Task name')).toHaveFocus());
    expect(screen.getByLabelText('Supplier')).toHaveValue('Cedar Bakery');
  });

  it('closes at once over an untouched template', async () => {
    mocks.currentProjectId = '12';
    mocks.templates = [{ id: '2', projectId: '12', taskType: 'task', body: '## Task notes' }];
    render(<QuickCreate />);
    await userEvent.keyboard('{Escape}');
    expect(question()).toBeNull();
    expect(stillOpen()).toBe(false);
  });

  it.each([
    ['project list', /personal/i, () => screen.queryByText('Menu refresh')],
    ['date picker', /^due date$/i, () => screen.queryAllByRole('gridcell')[0] ?? null],
  ])('Escape with the %s open closes only that', async (_name, control, popup) => {
    render(<QuickCreate />);
    await userEvent.type(screen.getByPlaceholderText('Task name'), 'Ship the thing');
    await userEvent.click(screen.getByRole('button', { name: control }));
    expect(popup()).toBeInTheDocument();
    await userEvent.keyboard('{Escape}');
    expect(popup()).toBeNull();
    expect(question()).toBeNull();
    expect(screen.getByPlaceholderText('Task name')).toHaveValue('Ship the thing');
  });
});

describe('one submit makes one task', () => {
  function pendingCreate() {
    let finish: (value: { task: { id: string; identifier: string; title: string } }) => void = () =>
      undefined;
    mocks.create.mockImplementation(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        })
    );
    return () =>
      act(async () => finish({ task: { id: '101', identifier: 'FLOW-101', title: 'Ship' } }));
  }
  const createButton = () => screen.getByRole('button', { name: /Create task|Creating/ });

  it('sends a double click once and keeps the button disabled while it is sent', async () => {
    const finish = pendingCreate();
    render(<QuickCreate />);
    fillTitle();
    fireEvent.click(createButton());
    fireEvent.click(createButton());
    expect(mocks.create).toHaveBeenCalledTimes(1);
    expect(createButton()).toBeDisabled();
    await finish();
    expect(mocks.create).toHaveBeenCalledTimes(1);
  });

  it('sends Ctrl+Enter followed by a click once', async () => {
    const finish = pendingCreate();
    render(<QuickCreate />);
    fillTitle();
    fireEvent.keyDown(screen.getByPlaceholderText('Task name'), { key: 'Enter', ctrlKey: true });
    fireEvent.click(createButton());
    expect(mocks.create).toHaveBeenCalledTimes(1);
    await finish();
    expect(mocks.create).toHaveBeenCalledTimes(1);
  });

  it('sends the same key again after a failure and a new one for the next task', async () => {
    window.sessionStorage.clear();
    mocks.create.mockRejectedValueOnce(new Error('network'));
    render(<QuickCreate />);
    fireEvent.click(screen.getByRole('checkbox', { name: 'Create more' }));
    fillTitle();
    create();
    await waitFor(() => expect(mocks.create).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(createButton()).not.toBeDisabled());
    create();
    await waitFor(() => expect(mocks.create).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.getByPlaceholderText('Task name')).toHaveValue(''));
    fillTitle();
    create();
    await waitFor(() => expect(mocks.create).toHaveBeenCalledTimes(3));
    const keys = mocks.create.mock.calls.map(([input]) => input.clientKey);
    expect(keys[0]).toEqual(expect.any(String));
    expect(keys[0]).not.toBe('');
    expect(keys[1]).toBe(keys[0]);
    expect(keys[2]).not.toBe(keys[0]);
  });
});
