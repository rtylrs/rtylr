import path from 'node:path';
import i18next from 'i18next';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import React from 'react';
import { render, screen, fireEvent, within } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach, beforeAll } from 'vitest';
import type { Notification } from '../../shared/schemas/notifications';

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => navigateMock,
}));

const makeNotification = (overrides: Partial<Notification>): Notification => ({
  id: '1',
  read: false,
  type: 'info',
  title: 'New order',
  body: 'You have a new order',
  app: 'pos',
  createdAt: new Date().toISOString(),
  eventType: '',
  actorName: '',
  subjectType: '',
  subjectTitle: '',
  contextLabel: '',
  contextColor: '',
  needsAction: false,
  done: false,
  ...overrides,
});

const assignment = (overrides: Partial<Notification> = {}) =>
  makeNotification({
    id: '10',
    app: 'flow',
    title: 'Assigned to you',
    body: 'Order winter stock',
    eventType: 'flow.task.assigned',
    actorId: '7',
    actorName: 'Rana Haddad',
    subjectType: 'task',
    subjectId: '41',
    subjectTitle: 'Order winter stock',
    contextLabel: 'Storefront',
    needsAction: true,
    link: '/flow/task/41',
    ...overrides,
  });

const comment = (id: string, body: string, overrides: Partial<Notification> = {}) =>
  makeNotification({
    id,
    app: 'flow',
    title: 'New comment on your task',
    body,
    eventType: 'flow.task.commented',
    actorId: '7',
    actorName: 'Rana Haddad',
    subjectType: 'task',
    subjectId: '42',
    subjectTitle: 'Update the opening hours',
    ...overrides,
  });

const navigateMock = vi.hoisted(() => vi.fn());
const markReadMock = vi.hoisted(() => vi.fn());
const markManyReadMock = vi.hoisted(() => vi.fn());
const markDoneMock = vi.hoisted(() => vi.fn());
const notificationsData = vi.hoisted(() => ({
  pages: undefined as { pages: { notifications: Notification[] }[] } | undefined,
  isLoading: false,
  isError: false,
  refetch: vi.fn(),
}));

const setPages = (list: Notification[]) => {
  notificationsData.pages = { pages: [{ notifications: list }] };
};

const snoozeMock = vi.hoisted(() => vi.fn());
const muteMock = vi.hoisted(() => vi.fn());
vi.mock('../../shared/hooks/queries/useNotificationPreferences', () => ({
  tomorrowMorning: () => new Date('2026-12-01T09:00:00'),
  useSnoozeNotification: () => ({ mutate: snoozeMock }),
  useMuteNotification: () => ({ mutate: muteMock }),
  useUnmute: () => ({ mutate: vi.fn() }),
}));

vi.mock('../../shared/hooks/queries/useNotifications', () => ({
  useNotifications: () => ({ data: [] }),
  useNotificationPages: () => ({
    data: notificationsData.pages,
    isLoading: notificationsData.isLoading,
    isError: notificationsData.isError,
    fetchNextPage: vi.fn(),
    hasNextPage: false,
    isFetchingNextPage: false,
    refetch: notificationsData.refetch,
  }),
  useMarkNotificationRead: () => ({ mutate: markReadMock }),
  useMarkNotificationsRead: () => ({ mutate: markManyReadMock }),
  useMarkNotificationDone: () => ({ mutate: markDoneMock }),
  useMarkAllNotificationsRead: () => ({ mutate: vi.fn() }),
}));

import Notifications, { resolveNotificationTarget } from './Notifications';

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales')));

beforeEach(() => {
  vi.clearAllMocks();
  notificationsData.pages = undefined;
  notificationsData.isLoading = false;
  notificationsData.isError = false;
});

const section = (name: string) =>
  screen.getByRole('heading', { name: new RegExp(`^${name}`) }).closest('section') as HTMLElement;

describe('notification link safety', () => {
  it('accepts an absolute Dash URL and keeps its internal path', () => {
    expect(
      resolveNotificationTarget(
        'https://dash.example.test/team?from=notification#pending',
        'https://app.example.test',
        'https://dash.example.test'
      )
    ).toMatchObject({
      path: '/team?from=notification#pending',
      isCurrentOrigin: false,
    });
  });
});

describe('Notifications', () => {
  it('shows the all-caught-up empty state with a refresh action', () => {
    setPages([]);
    render(<Notifications />);

    expect(screen.getByText(i18next.t('notifications.emptyAllCaughtUpTitle'))).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: i18next.t('common.refresh') }));
    expect(notificationsData.refetch).toHaveBeenCalledTimes(1);
  });

  it('says loading failed instead of claiming there is nothing', () => {
    notificationsData.isError = true;
    render(<Notifications />);

    expect(screen.getByRole('alert')).toHaveTextContent('Couldn’t load notifications');
    expect(
      screen.queryByText(i18next.t('notifications.emptyAllCaughtUpTitle'))
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(notificationsData.refetch).toHaveBeenCalledTimes(1);
  });

  it('puts work waiting for the reader first, as a sentence, with Done', () => {
    setPages([comment('20', 'The winter hours start on the 15th.'), assignment()]);
    render(<Notifications />);

    const needs = section('Needs you');
    expect(
      within(needs).getByText(
        (_, el) => el?.textContent === 'Rana Haddad assigned you Order winter stock'
      )
    ).toBeInTheDocument();
    expect(
      within(section('Updates')).getByText('The winter hours start on the 15th.')
    ).toBeInTheDocument();

    fireEvent.click(within(needs).getByRole('button', { name: 'Done' }));
    expect(markDoneMock).toHaveBeenCalledWith('10');
    expect(navigateMock).not.toHaveBeenCalled();
  });

  it('lists a handled item under updates, not under Needs you', () => {
    setPages([assignment({ done: true, read: true })]);
    render(<Notifications />);

    expect(screen.queryByRole('heading', { name: /^Needs you/ })).not.toBeInTheDocument();
    expect(
      within(section('Updates')).queryByRole('button', { name: 'Done' })
    ).not.toBeInTheDocument();
  });

  it('folds repeated updates on one task and marks them all read together', () => {
    setPages([comment('21', 'Newest note'), comment('20', 'Older note')]);
    render(<Notifications />);

    expect(screen.getAllByRole('listitem')).toHaveLength(1);
    expect(screen.getByText('+ 1 more update')).toBeInTheDocument();
    expect(screen.queryByText('Older note')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Mark as read' }));
    expect(markManyReadMock).toHaveBeenCalledWith(['21', '20']);
  });

  it('marks a linked notification read and navigates to its internal route', () => {
    setPages([assignment()]);
    render(<Notifications />);

    fireEvent.click(screen.getByText('Order winter stock'));
    expect(markReadMock).toHaveBeenCalledWith('10');
    expect(navigateMock).toHaveBeenCalledWith({ to: '/flow/task/41' });
  });

  it('does not navigate to an unsafe notification scheme', () => {
    setPages([makeNotification({ link: 'javascript:alert(1)' })]);
    render(<Notifications />);

    fireEvent.click(screen.getByText('New order'));
    expect(markReadMock).toHaveBeenCalledWith('1');
    expect(navigateMock).not.toHaveBeenCalled();
  });

  it('puts a notification off until tomorrow from its more menu', () => {
    setPages([comment('20', 'Looks good')]);
    render(<Notifications />);

    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.more') }));
    fireEvent.click(
      screen.getByRole('button', { name: i18next.t('notifications.remindTomorrow') })
    );

    expect(snoozeMock).toHaveBeenCalledWith(
      { id: '20', until: new Date('2026-12-01T09:00:00') },
      expect.any(Object)
    );
    expect(navigateMock).not.toHaveBeenCalled();
    expect(markReadMock).not.toHaveBeenCalled();
  });

  it('mutes the task a notification is about', () => {
    setPages([assignment()]);
    render(<Notifications />);

    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.more') }));
    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.mute.task') }));

    expect(muteMock).toHaveBeenCalledWith('10', expect.any(Object));
    expect(navigateMock).not.toHaveBeenCalled();
  });

  it('offers no mute for a notice that is not about a record', () => {
    setPages([makeNotification({ id: '30' })]);
    render(<Notifications />);

    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.more') }));
    expect(
      screen.getByRole('button', { name: i18next.t('notifications.remindTomorrow') })
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: i18next.t('notifications.mute.other') })
    ).not.toBeInTheDocument();
  });
});
