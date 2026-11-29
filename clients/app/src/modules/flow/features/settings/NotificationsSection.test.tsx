// @vitest-environment happy-dom
import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

const { getPreferences, updatePreferences } = vi.hoisted(() => ({
  getPreferences: vi.fn(),
  updatePreferences: vi.fn(),
}));

vi.mock('../../../../shared/lib/clients', () => ({
  notificationClient: {
    getPreferences,
    updatePreferences,
    listNotificationLevels: async () => ({ levels: [] }),
    setNotificationLevel: async () => ({}),
    getPushConfig: async () => ({ enabled: false, publicKey: '' }),
  },
}));

vi.mock('../../shared/services/flowApi', () => ({
  // FlowSettings imports a wide surface; the notifications section reaches none of it.
  flowApi: new Proxy({}, { get: () => vi.fn() }),
}));

vi.mock('@voxire/api', () => ({
  unwrap: async (value: unknown) => await value,
  createOneKitClient: () => new Proxy({}, { get: () => vi.fn() }),
  createRestRouteClient: () => new Proxy({}, { get: () => vi.fn() }),
  oneKitResult: vi.fn(),
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, values?: Record<string, string>) =>
      values?.event ? `${values.event} / ${values.channel}` : key,
  }),
  initReactI18next: { type: '3rdParty', init: () => undefined },
  Trans: ({ children }: { children: React.ReactNode }) => children,
}));

vi.mock('@tanstack/react-router', () => ({
  getRouteApi: () => ({ useSearch: () => ({}) }),
  Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
    <a href={to}>{children}</a>
  ),
}));

const toastError = vi.hoisted(() => vi.fn());
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: toastError } }));

import { NotificationsSection } from './FlowSettings';

const FLOW_EVENTS = [
  'flow.task.assigned',
  'flow.task.mentioned',
  'flow.task.commented',
  'flow.task.status_changed',
  'flow.task.due_soon',
  'flow.task.unblocked',
  'flow.task.keyword',
  'flow.task.reassigned',
  'flow.task.due_changed',
];

const preference = (eventType: string, channel: string, enabled: boolean) => ({
  eventType,
  channel,
  enabled,
  source: 'default',
  workspaceEnabled: enabled,
});

const serverPrefs = () => ({
  preferences: FLOW_EVENTS.flatMap((e) => [
    preference(e, 'in_app', e !== 'flow.task.status_changed'),
    preference(e, 'email', false),
    preference(e, 'push', false),
  ]),
  workspace: [],
  delivery: undefined,
  canManageWorkspace: false,
});

const renderSection = () => {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={queryClient}>
      <NotificationsSection />
    </QueryClientProvider>
  );
};

const assignedInApp = () =>
  screen.getByRole('switch', {
    name: 'notifications.settings.events.flow_task_assigned.label / notifications.settings.channels.in_app',
  });

beforeEach(() => {
  vi.clearAllMocks();
  getPreferences.mockResolvedValue(serverPrefs());
});

describe('Flow notification settings', () => {
  it('shows the Work rows of the shared settings, one switch per channel', async () => {
    renderSection();
    await waitFor(() => expect(screen.getAllByRole('switch')).toHaveLength(FLOW_EVENTS.length * 3));
    expect(assignedInApp()).toHaveAttribute('aria-checked', 'true');
    expect(
      screen.getByRole('switch', {
        name: 'notifications.settings.events.flow_task_status_changed.label / notifications.settings.channels.in_app',
      })
    ).toHaveAttribute('aria-checked', 'false');
    expect(
      screen.getByRole('link', { name: 'flow.settings.notifications.openAll' })
    ).toHaveAttribute('href', '/settings/notifications');
  });

  it('saves only the choice that changed', async () => {
    updatePreferences.mockResolvedValue({});
    renderSection();
    await waitFor(() => expect(assignedInApp()).toBeInTheDocument());
    // The refetch after saving reads the stored choice back, as the API does.
    const saved = serverPrefs();
    saved.preferences[0] = { ...saved.preferences[0], enabled: false, source: 'user' };
    getPreferences.mockResolvedValue(saved);

    fireEvent.click(assignedInApp());

    await waitFor(() => expect(assignedInApp()).toHaveAttribute('aria-checked', 'false'));
    await waitFor(() =>
      expect(updatePreferences).toHaveBeenCalledWith({
        preferences: [{ eventType: 'flow.task.assigned', channel: 'in_app', enabled: false }],
      })
    );
  });

  it('puts the switch back and says so when the save fails', async () => {
    let reject: (reason: Error) => void = () => undefined;
    updatePreferences.mockReturnValue(
      new Promise((_resolve, rej) => {
        reject = rej;
      })
    );
    renderSection();
    await waitFor(() => expect(assignedInApp()).toBeInTheDocument());

    fireEvent.click(assignedInApp());
    await waitFor(() => expect(assignedInApp()).toHaveAttribute('aria-checked', 'false'));
    // Hold the refetch on the old value so the revert is the hook's, not the server's.
    getPreferences.mockReturnValue(new Promise(() => undefined));
    await act(async () => reject(new Error('offline')));

    await waitFor(() => expect(assignedInApp()).toHaveAttribute('aria-checked', 'true'));
    expect(toastError).toHaveBeenCalledWith('flowToasts.notification.savePreferencesFailed');
  });
});
