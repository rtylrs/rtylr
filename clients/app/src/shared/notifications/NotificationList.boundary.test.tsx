import path from 'node:path';
import React from 'react';
import { render, screen } from '@testing-library/react';
import { describe, it, expect, vi, beforeAll, afterEach } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import type { Notification } from '../schemas/notifications';

vi.mock('@tanstack/react-router', () => ({ useNavigate: () => vi.fn() }));

const base: Notification = {
  id: '10',
  read: false,
  type: 'info',
  title: 'Commented',
  body: '',
  app: 'flow',
  createdAt: '2026-03-11T08:30:00Z',
  eventType: 'flow.task.commented',
  actorId: '7',
  actorName: 'Rana Haddad',
  subjectType: 'task',
  subjectId: '41',
  subjectTitle: 'Order winter stock',
  needsAction: false,
  done: false,
};

const pages = vi.hoisted(() => ({ list: [] as Notification[] }));

vi.mock('../../modules/flow/shared/lib/clients', () => ({ taskV2: { addComment: vi.fn() } }));
const snoozeMock = vi.hoisted(() => vi.fn());
const muteMock = vi.hoisted(() => vi.fn());
vi.mock('../hooks/queries/useNotificationPreferences', () => ({
  useNotificationPreferences: () => ({ data: undefined }),
  useSnoozeNotification: () => ({ mutate: snoozeMock }),
  useMuteNotification: () => ({ mutate: muteMock }),
  useUnmute: () => ({ mutate: vi.fn() }),
}));

vi.mock('../hooks/queries/useNotifications', () => ({
  useNotificationPages: () => ({
    data: { pages: [{ notifications: pages.list }] },
    isLoading: false,
    isError: false,
    refetch: vi.fn(),
    hasNextPage: false,
    fetchNextPage: vi.fn(),
    isFetchingNextPage: false,
  }),
  useMarkNotificationRead: () => ({ mutate: vi.fn() }),
  useMarkNotificationsRead: () => ({ mutate: vi.fn() }),
  useMarkNotificationDone: () => ({ mutate: vi.fn() }),
  useBulkNotifications: () => ({ mutate: vi.fn(), isPending: false }),
}));

// A row that cannot be drawn, whatever the reason.
vi.mock('./NotificationRow', () => ({
  NotificationRow: ({ notification }: { notification: Notification }) => {
    if (notification.title === 'broken') throw new Error('This row cannot be drawn');
    return <div role="listitem">{notification.subjectTitle}</div>;
  },
}));

import { NotificationList } from './NotificationList';

const locales = path.resolve(import.meta.dirname, '../../locales');
const list = [
  { ...base, id: '3', subjectId: '43', subjectTitle: 'Print the menus' },
  { ...base, id: '2', subjectId: '42', subjectTitle: 'Count the till', title: 'broken' },
  { ...base, id: '1', subjectId: '41', subjectTitle: 'Order winter stock' },
];

describe.each([
  ['en', 'This notification can’t be shown.'],
  ['ar', 'تعذّر عرض هذا الإشعار.'],
  ['fr', 'Impossible d’afficher cette notification.'],
])('a notification row that cannot be drawn, in %s', (language, line) => {
  beforeAll(() => initTestI18nFrom(locales, language));
  // React reports the caught error on the console; that is expected here.
  const quiet = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  afterEach(() => quiet.mockClear());

  it('leaves the other rows in place and says so in its own place', () => {
    pages.list = list;
    render(<NotificationList />);

    const rows = screen.getAllByRole('listitem').map((row) => row.textContent);
    expect(rows).toEqual(['Print the menus', line, 'Order winter stock']);
  });
});
