import path from 'node:path';
import React from 'react';
import { render, screen } from '@testing-library/react';
import { describe, it, expect, vi, beforeAll } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import type { Notification } from '../schemas/notifications';

vi.mock('@tanstack/react-router', () => ({ useNavigate: () => vi.fn() }));

const base: Notification = {
  contextLabel: '',
  contextColor: '',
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

const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
vi.mock('sonner', () => ({ toast: toastMock }));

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

vi.mock('./NotificationRow', () => ({
  NotificationRow: ({
    notification,
    onMute,
  }: {
    notification: Notification;
    onMute: (n: Notification) => void;
  }) => (
    <button type="button" onClick={() => onMute(notification)}>
      mute
    </button>
  ),
}));

import { NotificationList } from './NotificationList';

describe('the toast after muting, in Arabic', () => {
  beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales'), 'ar'));

  it('keeps the title apart from the sentence around it', () => {
    pages.list = [{ ...base, subjectTitle: '[Portal] Fix the board (v2)' }];
    muteMock.mockImplementation((_id: string, options: { onSuccess: () => void }) =>
      options.onSuccess()
    );
    render(<NotificationList />);
    screen.getByRole('button', { name: 'mute' }).click();

    expect(toastMock.success).toHaveBeenCalledTimes(1);
    expect(toastMock.success.mock.calls[0][0]).toBe(
      'تم الكتم. لن تصلك إشعارات عن \u2068[Portal] Fix the board (v2)\u2069 بعد الآن.'
    );
  });
});
