// @vitest-environment happy-dom
import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

const client = vi.hoisted(() => ({
  getPreferences: vi.fn(),
  updatePreferences: vi.fn(),
  updateWorkspaceDefaults: vi.fn(),
  resetPreferences: vi.fn(),
  listMutes: vi.fn(),
  removeMute: vi.fn(),
  snoozeNotification: vi.fn(),
  muteNotification: vi.fn(),
  getPushConfig: vi.fn(),
  getNotificationKeywords: vi.fn(),
  setNotificationKeywords: vi.fn(),
  getImportantPeople: vi.fn(),
  setImportantPeople: vi.fn(),
}));

const push = vi.hoisted(() => ({
  currentPushState: vi.fn(),
  enablePush: vi.fn(),
  disablePush: vi.fn(),
}));

vi.mock('../../../../../shared/lib/clients', () => ({ notificationClient: client }));
vi.mock('../../../../../shared/notifications/push', () => push);
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));
vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, values?: Record<string, string>) =>
      values?.event ? `${values.event} / ${values.channel}` : key,
    i18n: { language: 'en', dir: () => 'ltr' },
  }),
  Trans: ({ children }: { children: React.ReactNode }) => children,
}));

import NotificationSettings from './Notifications';

const EVENTS = [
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

const pref = (eventType: string, channel: string, enabled: boolean, source = 'default') => ({
  eventType,
  channel,
  enabled,
  source,
  workspaceEnabled: enabled,
});

const delivery = {
  emailMode: 'instant',
  digestTime: '08:00',
  timezone: 'Asia/Beirut',
  quietEnabled: true,
  quietStart: '20:00',
  quietEnd: '08:00',
  quietDays: 0b0111110,
};

const response = (overrides: Record<string, unknown> = {}) => ({
  preferences: EVENTS.flatMap((e) => [
    pref(e, 'in_app', true),
    pref(e, 'email', false),
    pref(e, 'push', false),
  ]),
  workspace: EVENTS.flatMap((e) => [
    pref(e, 'in_app', true),
    pref(e, 'email', false),
    pref(e, 'push', false),
  ]),
  delivery,
  canManageWorkspace: false,
  ...overrides,
});

const renderPage = () => {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={queryClient}>
      <NotificationSettings />
    </QueryClientProvider>
  );
};

const inApp = (event: string) =>
  screen.getByRole('switch', {
    name: `notifications.settings.events.${event}.label / notifications.settings.channels.in_app`,
  });

beforeEach(() => {
  vi.clearAllMocks();
  client.getPreferences.mockResolvedValue(response());
  client.listMutes.mockResolvedValue({ mutes: [], snoozed: [] });
  client.getPushConfig.mockResolvedValue({ enabled: false, publicKey: '' });
  push.currentPushState.mockResolvedValue('off');
  client.getNotificationKeywords.mockResolvedValue({ keywords: [] });
  client.getImportantPeople.mockResolvedValue({ userIds: [], people: [] });
  for (const fn of [
    client.updatePreferences,
    client.updateWorkspaceDefaults,
    client.resetPreferences,
    client.removeMute,
    client.snoozeNotification,
  ]) {
    fn.mockResolvedValue({});
  }
});

describe('Settings › Notifications', () => {
  it('shows a member their own grid without the workspace tab', async () => {
    renderPage();
    await waitFor(() =>
      expect(screen.getAllByRole('switch').length).toBeGreaterThan(EVENTS.length)
    );
    expect(screen.queryByRole('tab')).not.toBeInTheDocument();
    // Email sends now; only push is still marked Soon.
    expect(screen.getAllByText('notifications.settings.soon')).toHaveLength(1);
    // Nothing of their own yet, so there is nothing to reset.
    expect(screen.getByRole('button', { name: 'notifications.settings.reset' })).toBeDisabled();
  });

  it('saves a member’s own choice', async () => {
    renderPage();
    await waitFor(() => expect(inApp('flow_task_commented')).toBeInTheDocument());

    fireEvent.click(inApp('flow_task_commented'));

    await waitFor(() =>
      expect(client.updatePreferences).toHaveBeenCalledWith({
        preferences: [{ eventType: 'flow.task.commented', channel: 'in_app', enabled: false }],
      })
    );
    expect(client.updateWorkspaceDefaults).not.toHaveBeenCalled();
  });

  it('lets someone with their own choices go back to the workspace defaults', async () => {
    client.getPreferences.mockResolvedValue(
      response({
        preferences: EVENTS.map((e) =>
          pref(
            e,
            'in_app',
            e !== 'flow.task.assigned',
            e === 'flow.task.assigned' ? 'user' : 'default'
          )
        ),
      })
    );
    renderPage();
    const reset = await screen.findByRole('button', { name: 'notifications.settings.reset' });
    await waitFor(() => expect(reset).toBeEnabled());

    fireEvent.click(reset);

    await waitFor(() => expect(client.resetPreferences).toHaveBeenCalledWith({}));
  });

  it('gives an admin the workspace tab, which saves defaults rather than their own', async () => {
    client.getPreferences.mockResolvedValue(response({ canManageWorkspace: true }));
    renderPage();
    const workspaceTab = await screen.findByRole('tab', {
      name: 'notifications.settings.scopes.workspace',
    });

    fireEvent.click(workspaceTab);
    expect(workspaceTab).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByText('notifications.settings.workspaceNote')).toBeInTheDocument();
    // Delivery and mutes are personal, so they are not on the workspace tab.
    expect(screen.queryByText('notifications.settings.quiet.title')).not.toBeInTheDocument();

    fireEvent.click(inApp('flow_task_status_changed'));

    await waitFor(() =>
      expect(client.updateWorkspaceDefaults).toHaveBeenCalledWith({
        preferences: [{ eventType: 'flow.task.status_changed', channel: 'in_app', enabled: false }],
      })
    );
    expect(client.updatePreferences).not.toHaveBeenCalled();
  });

  it('saves quiet days as the bit mask the API stores', async () => {
    renderPage();
    const sunday = await screen.findByRole('button', { name: 'notifications.settings.days.sun' });
    expect(sunday).toHaveAttribute('aria-pressed', 'false');
    expect(screen.getByRole('button', { name: 'notifications.settings.days.mon' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );

    fireEvent.click(sunday);

    await waitFor(() =>
      expect(client.updatePreferences).toHaveBeenCalledWith({
        preferences: [],
        delivery: { ...delivery, quietDays: 0b0111111 },
      })
    );
  });

  it('lists mutes and snoozes and undoes each', async () => {
    client.listMutes.mockResolvedValue({
      mutes: [
        {
          app: 'flow',
          subjectType: 'task',
          subjectId: '41',
          subjectTitle: 'Photograph the menu',
          contextLabel: 'Storefront',
        },
      ],
      snoozed: [
        {
          id: '9',
          app: 'flow',
          title: 'Assigned to you',
          subjectTitle: 'Fix the till',
          contextLabel: '',
          until: '2026-12-01T07:00:00Z',
        },
      ],
    });
    renderPage();
    const muted = (await screen.findByText('Photograph the menu')).closest('li') as HTMLElement;
    const snoozed = screen.getByText('Fix the till').closest('li') as HTMLElement;

    fireEvent.click(
      within(muted).getByRole('button', { name: 'notifications.settings.muted.unmute' })
    );
    fireEvent.click(
      within(snoozed).getByRole('button', { name: 'notifications.settings.muted.showNow' })
    );

    await waitFor(() =>
      expect(client.removeMute).toHaveBeenCalledWith({
        app: 'flow',
        subjectType: 'task',
        subjectId: '41',
      })
    );
    await waitFor(() =>
      expect(client.snoozeNotification).toHaveBeenCalledWith({ id: '9', until: '' })
    );
  });

  it('hides the device card and keeps push marked Soon while the server has no push keys', async () => {
    renderPage();
    await screen.findByText('notifications.settings.quiet.title');
    await waitFor(() => expect(client.getPushConfig).toHaveBeenCalled());
    expect(screen.getAllByText('notifications.settings.soon')).toHaveLength(1);
    expect(screen.queryByText('notifications.settings.push.title')).not.toBeInTheDocument();
    expect(push.currentPushState).not.toHaveBeenCalled();
  });

  it('turns banners on for this browser with the server key, and off again', async () => {
    client.getPushConfig.mockResolvedValue({ enabled: true, publicKey: 'BKey' });
    push.enablePush.mockResolvedValue('on');
    push.disablePush.mockResolvedValue('off');
    renderPage();

    const turnOn = await screen.findByRole('button', {
      name: 'notifications.settings.push.turnOn',
    });
    // Push sends now, so nothing is Soon.
    expect(screen.queryByText('notifications.settings.soon')).not.toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveTextContent('notifications.settings.push.off');

    fireEvent.click(turnOn);
    await waitFor(() => expect(push.enablePush).toHaveBeenCalledWith('BKey'));
    const turnOff = await screen.findByRole('button', {
      name: 'notifications.settings.push.turnOff',
    });
    expect(screen.getByRole('status')).toHaveTextContent('notifications.settings.push.on');

    fireEvent.click(turnOff);
    await waitFor(() => expect(push.disablePush).toHaveBeenCalled());
    expect(
      await screen.findByRole('button', { name: 'notifications.settings.push.turnOn' })
    ).toBeInTheDocument();
  });

  it.each([
    ['blocked', 'notifications.settings.push.blocked'],
    ['ios-tab', 'notifications.settings.push.iosTab'],
    ['unsupported', 'notifications.settings.push.unsupported'],
  ])('explains what to do when this browser is %s', async (state, text) => {
    client.getPushConfig.mockResolvedValue({ enabled: true, publicKey: 'BKey' });
    push.currentPushState.mockResolvedValue(state);
    renderPage();

    expect(await screen.findByRole('note')).toHaveTextContent(text);
    expect(
      screen.queryByRole('button', { name: 'notifications.settings.push.turnOn' })
    ).not.toBeInTheDocument();
  });

  it('says so when turning on fails, and shows where things stand', async () => {
    client.getPushConfig.mockResolvedValue({ enabled: true, publicKey: 'BKey' });
    push.enablePush.mockRejectedValue(new Error('push service down'));
    renderPage();

    fireEvent.click(
      await screen.findByRole('button', { name: 'notifications.settings.push.turnOn' })
    );

    const { toast } = await import('sonner');
    await waitFor(() =>
      expect(toast.error).toHaveBeenCalledWith('notifications.settings.push.failed')
    );
    expect(
      await screen.findByRole('button', { name: 'notifications.settings.push.turnOn' })
    ).toBeEnabled();
  });

  it('says when the settings could not load', async () => {
    client.getPreferences.mockRejectedValue(new Error('offline'));
    renderPage();

    expect(await screen.findByRole('alert')).toHaveTextContent('notifications.settings.loadFailed');
    fireEvent.click(screen.getByRole('button', { name: 'notifications.retry' }));
    await waitFor(() => expect(client.getPreferences).toHaveBeenCalledTimes(2));
  });
});
