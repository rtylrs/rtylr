import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { toast } from 'sonner';
import { initTestI18n } from '../testing/i18n';

const { getUserSettings, updateUserSettings } = vi.hoisted(() => ({
  getUserSettings: vi.fn(),
  updateUserSettings: vi.fn(),
}));

vi.mock('../services/flowApi', () => ({
  flowApi: { getUserSettings, updateUserSettings },
}));

// The real unwrap takes a neverthrow ResultAsync and reads isOk()/value. The
// hook's cache behaviour is what is under test here, not that plumbing, so
// unwrap becomes an await and the flowApi mocks resolve plain objects.
vi.mock('@voxire/api', () => ({
  unwrap: async (value: unknown) => await value,
}));

vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

import {
  SIDEBAR_GROUP_IDS,
  createDefaultSidebarPreferences,
  parseSidebarPreferences,
  recordRecentSidebarPage,
  serializeSidebarPreferences,
  sidebarSettingsQueryKey,
  updatePreferencesCopy,
  useSidebarPreferences,
  type SidebarPreferences,
} from './sidebarPreferences';

describe('sidebar preferences', () => {
  it('starts with the system groups and top navigation', () => {
    const preferences = createDefaultSidebarPreferences();

    // Projects first, deliberately. With it last, three projects put P-Alpha at
    // y=1080 in a 900px viewport, below a fold with no scrollbar and no fade to
    // say the region scrolled (#1076).
    expect(preferences.groupOrder).toEqual(['projects', 'plan', 'team', 'time']);
    expect(preferences.topLevelItemIds).toEqual([
      'builtin:inbox',
      'builtin:my-issues',
      'builtin:team-tasks',
      'builtin:today',
      'builtin:projects-shortcut',
      'builtin:triage',
    ]);
  });

  it('puts a built-in added since the user saved next to its default neighbour', () => {
    // A sidebar saved before Team tasks existed, with the user's own order.
    const stored = JSON.stringify({
      version: 1,
      groupOrder: [...SIDEBAR_GROUP_IDS],
      groups: [],
      items: [],
      topLevelItemIds: [
        'builtin:triage',
        'builtin:my-issues',
        'builtin:inbox',
        'builtin:today',
        'builtin:projects-shortcut',
      ],
    });
    expect(parseSidebarPreferences(stored).topLevelItemIds).toEqual([
      'builtin:triage',
      'builtin:my-issues',
      'builtin:team-tasks',
      'builtin:inbox',
      'builtin:today',
      'builtin:projects-shortcut',
    ]);
  });

  it('keeps personal changes while adding new system items', () => {
    const current = createDefaultSidebarPreferences();
    current.items.find((item) => item.id === 'builtin:inbox')!.visible = false;
    const parsed = parseSidebarPreferences(serializeSidebarPreferences(current));

    expect(parsed.items.find((item) => item.id === 'builtin:inbox')?.visible).toBe(false);
    expect(parsed.items.some((item) => item.id === 'builtin:archive')).toBe(true);
  });

  it('limits recent pages to five and keeps the newest first', () => {
    let preferences = createDefaultSidebarPreferences();
    for (let index = 0; index < 6; index += 1) {
      preferences = recordRecentSidebarPage(preferences, `/page-${index}`, `Page ${index}`);
    }

    const recent = preferences.groups.find((group) => group.id === 'recent');
    expect(recent?.itemIds).toHaveLength(5);
    expect(recent?.itemIds[0]).toBe('recent:/page-5');
    expect(preferences.items.some((item) => item.id === 'recent:/page-0')).toBe(false);
  });

  it('does not mutate the current preference document while copying it', () => {
    const current = createDefaultSidebarPreferences();
    const copy = updatePreferencesCopy(current);
    copy.groups[0].itemIds.reverse();
    copy.items[0].visible = false;

    expect(current.groups[0].itemIds).not.toEqual(copy.groups[0].itemIds);
    expect(current.items[0].visible).toBe(true);
  });
});

describe('useSidebarPreferences save does not clobber the cache (#1059)', () => {
  // The endpoint really does answer `200 {}`: UpdateUserSettingsResponse
  // carries no fields. Caching that response as the settings object is the
  // defect, so the mock resolves an empty object rather than echoing.
  beforeEach(async () => {
    await initTestI18n();
    vi.clearAllMocks();
    updateUserSettings.mockImplementation(async () => ({}));
  });

  const withRecentGroup = (): string => {
    const prefs = createDefaultSidebarPreferences();
    prefs.groupOrder = [...prefs.groupOrder, 'recent'];
    prefs.groups = [
      ...prefs.groups,
      {
        id: 'recent',
        kind: 'recent',
        label: 'flow.sidebar.recent',
        icon: 'clock',
        itemIds: [],
        visible: true,
        collapsed: false,
      },
    ];
    return serializeSidebarPreferences(prefs);
  };

  const renderPrefs = async () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const wrapper = ({ children }: { children: React.ReactNode }): React.JSX.Element =>
      React.createElement(QueryClientProvider, { client: queryClient }, children);
    const view = renderHook(() => useSidebarPreferences(), { wrapper });
    await waitFor(() => expect(view.result.current.isLoading).toBe(false));
    return { ...view, queryClient };
  };

  it('silently persists routine sidebar changes', async () => {
    getUserSettings.mockResolvedValue({ sidebarPreferences: withRecentGroup() });
    const { result } = await renderPrefs();
    await act(async () =>
      result.current.update((draft) => ({
        ...draft,
        groups: draft.groups.map((group) =>
          group.id === 'projects' ? { ...group, collapsed: true } : group
        ),
      }))
    );
    await waitFor(() => expect(result.current.isSaving).toBe(false));
    expect(updateUserSettings).toHaveBeenCalledOnce();
    expect(
      result.current.preferences.groups.find((group) => group.id === 'projects')?.collapsed
    ).toBe(true);
    expect(toast.success).not.toHaveBeenCalled();
  });
  it('reports a failed preference save and restores the previous layout', async () => {
    getUserSettings.mockResolvedValue({ sidebarPreferences: withRecentGroup() });
    updateUserSettings.mockRejectedValue(new Error('Save failed'));
    const { result } = await renderPrefs();
    await act(async () =>
      result.current.update((draft) => ({
        ...draft,
        groups: draft.groups.map((group) =>
          group.id === 'projects' ? { ...group, collapsed: true } : group
        ),
      }))
    );
    await waitFor(() =>
      expect(toast.error).toHaveBeenCalledWith(
        'Sidebar could not be saved. Check your connection and try again.'
      )
    );
    expect(
      result.current.preferences.groups.find((group) => group.id === 'projects')?.collapsed
    ).toBe(false);
  });

  it('keeps the custom groups after a successful save', async () => {
    getUserSettings.mockResolvedValue({
      taskAssigned: true,
      taskComments: true,
      mentions: true,
      statusChanges: false,
      weeklyDigest: true,
      emailNotifications: false,
      sidebarPreferences: withRecentGroup(),
    });

    const { result, queryClient } = await renderPrefs();
    expect(result.current.preferences.groupOrder).toContain('recent');

    await act(async () => {
      result.current.update((draft) => draft);
    });
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledTimes(1));

    // The cache entry must still describe the settings, not the empty response.
    const cached = queryClient.getQueryData(sidebarSettingsQueryKey) as
      { sidebarPreferences?: string } | undefined;
    expect(cached?.sidebarPreferences).toBeTruthy();
    expect(Object.keys(cached ?? {})).not.toEqual([]);

    // And the hook, which re-derives from that entry, must not fall back.
    await waitFor(() => expect(result.current.preferences.groupOrder).toContain('recent'));
  });

  it('keeps the notification booleans, so a later save cannot send a partial body', async () => {
    getUserSettings.mockResolvedValue({
      taskAssigned: true,
      taskComments: true,
      mentions: true,
      statusChanges: true,
      weeklyDigest: true,
      emailNotifications: true,
      sidebarPreferences: withRecentGroup(),
    });

    const { result, queryClient } = await renderPrefs();
    await act(async () => {
      result.current.update((draft) => draft);
    });
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledTimes(1));

    const cached = queryClient.getQueryData(sidebarSettingsQueryKey) as
      Record<string, unknown> | undefined;
    expect(cached).toMatchObject({
      taskAssigned: true,
      taskComments: true,
      mentions: true,
      statusChanges: true,
      weeklyDigest: true,
      emailNotifications: true,
    });
  });

  it('sends the settings it already holds rather than the defaults', async () => {
    getUserSettings.mockResolvedValue({
      taskAssigned: false,
      taskComments: false,
      mentions: false,
      statusChanges: false,
      weeklyDigest: false,
      emailNotifications: false,
      sidebarPreferences: withRecentGroup(),
    });

    const { result } = await renderPrefs();
    await act(async () => {
      result.current.update((draft) => draft);
    });
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledTimes(1));

    // defaultSettings has taskAssigned/mentions/weeklyDigest true, so if the
    // payload came from the defaults rather than the loaded settings these
    // would flip back on behind the user.
    expect(updateUserSettings.mock.calls[0][0]).toMatchObject({
      taskAssigned: false,
      mentions: false,
      weeklyDigest: false,
    });
  });
});

describe('sidebar defaults keep projects above the fold (#1076)', () => {
  it('collapses the long groups and leaves projects open', () => {
    // Expanded, Plan's five items and Time's six pushed the project list off
    // the bottom of the viewport.
    const byId = new Map(createDefaultSidebarPreferences().groups.map((g) => [g.id, g]));
    expect(byId.get('plan')?.collapsed).toBe(true);
    expect(byId.get('team')?.collapsed).toBe(true);
    expect(byId.get('time')?.collapsed).toBe(true);
    expect(byId.get('projects')?.collapsed).toBe(false);
  });

  it('keeps a group order the user saved, rather than reimposing the default', () => {
    const stored = JSON.stringify({
      version: 1,
      groupOrder: ['time', 'projects', 'plan', 'team'],
      groups: [],
      items: [],
      topLevelItemIds: [],
    });
    expect(parseSidebarPreferences(stored).groupOrder).toEqual([
      'time',
      'projects',
      'plan',
      'team',
    ]);
  });

  it('keeps a group the user expanded expanded', () => {
    const stored = JSON.stringify({
      version: 1,
      groupOrder: [...SIDEBAR_GROUP_IDS],
      // icon is required by normalizeGroup: without it the group is dropped and
      // the default wins, which is not what a real serialized payload looks like.
      groups: [
        {
          id: 'plan',
          kind: 'system',
          label: 'flow.shell.plan',
          icon: 'map',
          itemIds: [],
          visible: true,
          collapsed: false,
        },
      ],
      items: [],
      topLevelItemIds: [],
    });
    const plan = parseSidebarPreferences(stored).groups.find((g) => g.id === 'plan');
    expect(plan?.collapsed).toBe(false);
  });

  it('appends a group missing from a stored order rather than dropping it', () => {
    const stored = JSON.stringify({
      version: 1,
      groupOrder: ['plan'],
      groups: [],
      items: [],
      topLevelItemIds: [],
    });
    const order = parseSidebarPreferences(stored).groupOrder;
    expect(order[0]).toBe('plan');
    expect([...order].sort()).toEqual([...SIDEBAR_GROUP_IDS].sort());
  });
});

describe('useSidebarPreferences keeps one shared document (#1484)', () => {
  const settingsBody = (preferences: SidebarPreferences): Record<string, unknown> => ({
    taskAssigned: true,
    taskComments: true,
    mentions: true,
    statusChanges: false,
    weeklyDigest: true,
    emailNotifications: false,
    sidebarPreferences: serializeSidebarPreferences(preferences),
  });

  // The settings section hiding the Plan group is the concrete change from the
  // report: it is made on one instance while the layout's autosave is in flight.
  const hidePlanGroup = (draft: SidebarPreferences): SidebarPreferences => {
    const plan = draft.groups.find((group) => group.id === 'plan');
    if (plan) plan.visible = false;
    return draft;
  };

  const isPlanVisible = (preferences: SidebarPreferences): boolean =>
    preferences.groups.find((group) => group.id === 'plan')?.visible !== false;

  const renderInstances = async () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const wrapper = ({ children }: { children: React.ReactNode }): React.JSX.Element =>
      React.createElement(QueryClientProvider, { client: queryClient }, children);
    const layout = renderHook(() => useSidebarPreferences(), { wrapper });
    const settings = renderHook(() => useSidebarPreferences(), { wrapper });
    await waitFor(() => {
      expect(layout.result.current.isLoading).toBe(false);
      expect(settings.result.current.isLoading).toBe(false);
    });
    return { layout, settings, queryClient };
  };

  beforeEach(() => {
    vi.clearAllMocks();
    getUserSettings.mockResolvedValue(settingsBody(createDefaultSidebarPreferences()));
  });

  it('sends the change another instance made while its own save was in flight', async () => {
    let releaseFirst: () => void = () => undefined;
    const first = new Promise<void>((resolve) => {
      releaseFirst = resolve;
    });
    let calls = 0;
    updateUserSettings.mockImplementation(async () => {
      calls += 1;
      if (calls === 1) await first;
      return {};
    });

    const { layout, settings } = await renderInstances();

    await act(async () => {
      settings.result.current.update(hidePlanGroup);
    });
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledTimes(1));

    // The layout instance must already read the settings instance's change...
    await waitFor(() => expect(isPlanVisible(layout.result.current.preferences)).toBe(false));

    // ...so its own recent-page autosave cannot send a document without it.
    await act(async () => {
      layout.result.current.update((draft) =>
        recordRecentSidebarPage(draft, '/flow/inbox', 'Inbox')
      );
    });
    releaseFirst();
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledTimes(2));

    const sent = parseSidebarPreferences(
      (updateUserSettings.mock.calls[1][0] as { sidebarPreferences: string }).sidebarPreferences
    );
    expect(isPlanVisible(sent)).toBe(false);
    expect(sent.groups.find((group) => group.id === 'recent')?.itemIds).toContain(
      'recent:/flow/inbox'
    );
  });

  it('rolls back to the document from before the failed write', async () => {
    let rejectSave: (error: Error) => void = () => undefined;
    updateUserSettings.mockImplementation(
      () =>
        new Promise((_resolve, reject) => {
          rejectSave = reject;
        })
    );

    const { layout, queryClient } = await renderInstances();
    await act(async () => {
      layout.result.current.update(hidePlanGroup);
    });
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledTimes(1));

    // Optimistic: the hook and the shared cache both hold the new document.
    expect(isPlanVisible(layout.result.current.preferences)).toBe(false);
    const optimistic = queryClient.getQueryData(sidebarSettingsQueryKey) as {
      sidebarPreferences?: string;
    };
    expect(isPlanVisible(parseSidebarPreferences(optimistic.sidebarPreferences))).toBe(false);

    await act(async () => {
      rejectSave(new Error('500'));
    });

    await waitFor(() => expect(isPlanVisible(layout.result.current.preferences)).toBe(true));
    const restored = queryClient.getQueryData(sidebarSettingsQueryKey) as {
      sidebarPreferences?: string;
    };
    expect(isPlanVisible(parseSidebarPreferences(restored.sidebarPreferences))).toBe(true);
  });
});

describe('useSidebarPreferences never loses the saved document', () => {
  interface Deferred {
    promise: Promise<Record<string, unknown>>;
    resolve: (value: Record<string, unknown>) => void;
    reject: (error: Error) => void;
  }
  const deferred = (): Deferred => {
    let resolve: Deferred['resolve'] = () => undefined;
    let reject: Deferred['reject'] = () => undefined;
    const promise = new Promise<Record<string, unknown>>((onResolve, onReject) => {
      resolve = onResolve;
      reject = onReject;
    });
    return { promise, resolve, reject };
  };
  const body = (preferences: SidebarPreferences): Record<string, unknown> => ({
    taskAssigned: false,
    taskComments: false,
    mentions: false,
    statusChanges: true,
    weeklyDigest: false,
    emailNotifications: true,
    sidebarPreferences: serializeSidebarPreferences(preferences),
  });
  const toggle =
    (groupId: string) =>
    (draft: SidebarPreferences): SidebarPreferences => ({
      ...draft,
      groups: draft.groups.map((group) =>
        group.id === groupId ? { ...group, visible: !group.visible } : group
      ),
    });
  const hidden = (preferences: SidebarPreferences): string[] =>
    preferences.groups.filter((group) => !group.visible).map((group) => group.id);
  const collapsed = (preferences: SidebarPreferences, groupId: string): boolean | undefined =>
    preferences.groups.find((group) => group.id === groupId)?.collapsed;

  const setup = () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const wrapper = ({ children }: { children: React.ReactNode }): React.JSX.Element =>
      React.createElement(QueryClientProvider, { client: queryClient }, children);
    const cachedHidden = (): string[] =>
      hidden(
        parseSidebarPreferences(
          queryClient.getQueryData<{ sidebarPreferences?: string }>(sidebarSettingsQueryKey)
            ?.sidebarPreferences
        )
      );
    return {
      ...renderHook(() => useSidebarPreferences(), { wrapper }),
      queryClient,
      cachedHidden,
    };
  };
  const setupLoaded = async () => {
    const view = setup();
    await waitFor(() => expect(view.result.current.isLoading).toBe(false));
    return view;
  };

  beforeEach(async () => {
    await initTestI18n();
    vi.resetAllMocks();
    updateUserSettings.mockResolvedValue({});
    getUserSettings.mockResolvedValue(body(toggle('time')(createDefaultSidebarPreferences())));
  });

  it('reports a failed load until one succeeds', async () => {
    getUserSettings.mockRejectedValueOnce(new Error('500'));
    const { result } = await setupLoaded();
    expect(result.current.hasLoadFailed).toBe(true);
    await act(async () => result.current.reload());
    await waitFor(() => expect(result.current.hasLoadFailed).toBe(false));
    expect(hidden(result.current.preferences)).toEqual(['time']);
  });

  it('sends nothing after a failed load, says so and loads again', async () => {
    getUserSettings.mockRejectedValueOnce(new Error('500'));
    const { result } = await setupLoaded();
    await act(async () => result.current.update(toggle('plan')));
    expect(updateUserSettings).not.toHaveBeenCalled();
    expect(toast.error).toHaveBeenCalledWith(
      'Sidebar could not be saved. Check your connection and try again.'
    );

    // The next try starts from the saved document, not from the defaults.
    await waitFor(() => expect(hidden(result.current.preferences)).toEqual(['time']));
    await act(async () => result.current.update(toggle('plan')));
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledOnce());
    const sent = updateUserSettings.mock.calls[0][0] as { sidebarPreferences: string };
    expect(sent).toMatchObject({ taskAssigned: false, statusChanges: true, weeklyDigest: false });
    expect(hidden(parseSidebarPreferences(sent.sidebarPreferences))).toEqual(['plan', 'time']);
  });

  it('sends nothing before the first load answers', async () => {
    const load = deferred();
    getUserSettings.mockReturnValue(load.promise);
    const { result } = setup();
    await act(async () => result.current.update(toggle('plan')));
    expect(updateUserSettings).not.toHaveBeenCalled();
    await act(async () => load.resolve(body(toggle('time')(createDefaultSidebarPreferences()))));
    await waitFor(() => expect(hidden(result.current.preferences)).toEqual(['time']));
  });

  it('still opens a group in the sidebar when nothing could be loaded', async () => {
    getUserSettings.mockRejectedValueOnce(new Error('500'));
    const { result } = await setupLoaded();
    expect(collapsed(result.current.preferences, 'plan')).toBe(true);
    act(() => result.current.toggleGroup('plan'));
    expect(collapsed(result.current.preferences, 'plan')).toBe(false);
    expect(updateUserSettings).not.toHaveBeenCalled();
    expect(toast.error).not.toHaveBeenCalled();
  });

  it('keeps the loaded document when a later load fails', async () => {
    const { result, queryClient } = await setupLoaded();
    getUserSettings.mockRejectedValueOnce(new Error('500'));
    await act(async () => queryClient.refetchQueries({ queryKey: sidebarSettingsQueryKey }));
    expect(result.current.hasLoadFailed).toBe(false);
    await act(async () => result.current.update(toggle('plan')));
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledOnce());
    expect(hidden(result.current.preferences)).toEqual(['plan', 'time']);
  });

  it('ignores a load that was in flight when the change was made', async () => {
    const { result, queryClient, cachedHidden } = await setupLoaded();
    const reload = deferred();
    getUserSettings.mockReturnValueOnce(reload.promise);
    act(() => void queryClient.refetchQueries({ queryKey: sidebarSettingsQueryKey }));
    // On screen at once: nothing waits for the cancelled load.
    act(() => {
      result.current.update(toggle('plan'));
      expect(cachedHidden()).toEqual(['plan', 'time']);
    });
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledOnce());
    await waitFor(() => expect(result.current.isSaving).toBe(false));

    await act(async () => reload.resolve(body(createDefaultSidebarPreferences())));
    expect(cachedHidden()).toEqual(['plan', 'time']);
    await act(async () => result.current.update(toggle('team')));
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledTimes(2));
    const sent = updateUserSettings.mock.calls[1][0] as { sidebarPreferences: string };
    expect(hidden(parseSidebarPreferences(sent.sidebarPreferences))).toEqual([
      'plan',
      'team',
      'time',
    ]);
  });

  it.each(['before', 'after'])(
    'ignores a load that started during a save and answers %s it',
    async (order) => {
      const { result, queryClient, cachedHidden } = await setupLoaded();
      const saving = deferred();
      const reload = deferred();
      updateUserSettings.mockReturnValueOnce(saving.promise);
      await act(async () => result.current.update(toggle('plan')));
      getUserSettings.mockReturnValueOnce(reload.promise);
      act(() => void queryClient.refetchQueries({ queryKey: sidebarSettingsQueryKey }));
      const old = body(createDefaultSidebarPreferences());
      if (order === 'before') await act(async () => reload.resolve(old));
      await act(async () => saving.resolve({}));
      await waitFor(() => expect(result.current.isSaving).toBe(false));
      if (order === 'after') await act(async () => reload.resolve(old));
      expect(cachedHidden()).toEqual(['plan', 'time']);
    }
  );

  it('goes back to the last accepted document when two quick changes both fail', async () => {
    const first = deferred();
    const second = deferred();
    updateUserSettings.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    const { result, cachedHidden } = await setupLoaded();
    act(() => result.current.update(toggle('plan')));
    act(() => result.current.update(toggle('team')));
    expect(cachedHidden()).toEqual(['plan', 'team', 'time']);
    await act(async () => first.reject(new Error('500')));
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledTimes(2));
    await act(async () => second.reject(new Error('500')));
    await waitFor(() => expect(cachedHidden()).toEqual(['time']));
    await waitFor(() => expect(hidden(result.current.preferences)).toEqual(['time']));
  });

  it('keeps the first of two quick changes when only the second fails', async () => {
    const second = deferred();
    updateUserSettings.mockResolvedValueOnce({}).mockReturnValueOnce(second.promise);
    const { result } = await setupLoaded();
    act(() => result.current.update(toggle('plan')));
    act(() => result.current.update(toggle('team')));
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledTimes(2));
    await act(async () => second.reject(new Error('500')));
    await waitFor(() => expect(hidden(result.current.preferences)).toEqual(['plan', 'time']));
  });

  it('keeps a repeated change that is saved after its first try failed', async () => {
    const first = deferred();
    updateUserSettings.mockReturnValueOnce(first.promise);
    const { result } = await setupLoaded();
    act(() => result.current.update(toggle('plan')));
    act(() => result.current.update(toggle('plan')));
    act(() => result.current.update(toggle('plan')));
    await act(async () => first.reject(new Error('500')));
    await waitFor(() => expect(updateUserSettings).toHaveBeenCalledTimes(3));
    await waitFor(() => expect(result.current.isSaving).toBe(false));
    expect(hidden(result.current.preferences)).toEqual(['plan', 'time']);
  });

  it('goes back even when the page is closed before the answer', async () => {
    const save = deferred();
    updateUserSettings.mockReturnValueOnce(save.promise);
    const { result, unmount, cachedHidden } = await setupLoaded();
    await act(async () => result.current.update(toggle('plan')));
    expect(cachedHidden()).toEqual(['plan', 'time']);
    unmount();
    await act(async () => save.reject(new Error('500')));
    await waitFor(() => expect(cachedHidden()).toEqual(['time']));
    expect(toast.error).toHaveBeenCalledOnce();
  });
});
