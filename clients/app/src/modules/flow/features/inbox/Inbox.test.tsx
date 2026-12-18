import path from 'node:path';
import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach, beforeAll } from 'vitest';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';
import type { Notification } from '../../../../shared/schemas/notifications';

vi.mock('@voxire/i18n', () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en-US' } }),
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({ useNavigate: () => navigateMock }));

const navigateMock = vi.hoisted(() => vi.fn());
const openTaskMock = vi.hoisted(() => vi.fn());
const markAllMutate = vi.hoisted(() => vi.fn());
const markReadMutate = vi.hoisted(() => vi.fn());
const list = vi.hoisted(() => ({
  app: undefined as string | undefined,
  data: [] as Notification[],
  isError: false,
  refetch: vi.fn(),
}));

vi.mock('../../shared/lib/useOpenTask', () => ({ useOpenTask: () => openTaskMock }));
vi.mock('./useNotifications', () => ({
  useNotifications: () => ({ data: list.data }),
  useMarkAllNotificationsRead: () => ({ mutate: markAllMutate, isPending: false }),
}));
vi.mock('../../shared/lib/clients', () => ({ taskV2: { addComment: vi.fn() } }));
const snoozeMock = vi.hoisted(() => vi.fn());
const muteMock = vi.hoisted(() => vi.fn());
vi.mock('../../../../shared/hooks/queries/useNotificationPreferences', () => ({
  useNotificationPreferences: () => ({ data: undefined }),
  useSnoozeNotification: () => ({ mutate: snoozeMock }),
  useMuteNotification: () => ({ mutate: muteMock }),
  useUnmute: () => ({ mutate: vi.fn() }),
}));

vi.mock('../../../../shared/hooks/queries/useNotifications', () => ({
  useNotificationPages: (app?: string, filter?: { needsYou?: boolean }) => {
    list.app = app;
    return {
      data: { pages: [{ notifications: list.data }] },
      isLoading: false,
      isError: list.isError,
      refetch: filter?.needsYou ? vi.fn() : list.refetch,
      hasNextPage: false,
      fetchNextPage: vi.fn(),
      isFetchingNextPage: false,
    };
  },
  useMarkNotificationRead: () => ({ mutate: markReadMutate }),
  useMarkNotificationsRead: () => ({ mutate: vi.fn() }),
  useMarkNotificationDone: () => ({ mutate: vi.fn() }),
  useBulkNotifications: () => ({ mutate: vi.fn(), isPending: false }),
}));

import Inbox from './Inbox';

const assigned: Notification = {
  id: 'n1',
  read: false,
  type: 'info',
  title: 'Assigned to you',
  body: '',
  app: 'flow',
  createdAt: new Date().toISOString(),
  eventType: 'flow.task.assigned',
  actorId: '7',
  actorName: 'Rana Haddad',
  subjectType: 'task',
  subjectId: '41',
  subjectTitle: 'Order winter stock',
  contextLabel: 'Storefront',
  contextColor: '#0e4d3b',
  needsAction: true,
  done: false,
  link: '/flow/task/41',
};

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../../../locales')));

beforeEach(() => {
  vi.clearAllMocks();
  list.data = [];
  list.isError = false;
});

describe('Flow inbox', () => {
  it('reads the shared list narrowed to Flow', () => {
    render(<Inbox />);
    expect(list.app).toBe('flow');
  });

  it('opens a task in the drawer, marks it read, and does not navigate away', () => {
    list.data = [assigned];
    render(<Inbox />);

    fireEvent.click(screen.getByText('Order winter stock'));
    expect(openTaskMock).toHaveBeenCalledWith('41');
    expect(markReadMutate).toHaveBeenCalledWith('n1');
    expect(navigateMock).not.toHaveBeenCalled();
  });

  it('marks only Flow notifications read from the header', () => {
    list.data = [assigned];
    render(<Inbox />);

    fireEvent.click(screen.getByRole('button', { name: /flowInbox.markAllRead/ }));
    expect(markAllMutate).toHaveBeenCalledTimes(1);
  });

  it('shows a failed load as a failure, with a retry', () => {
    list.isError = true;
    render(<Inbox />);

    expect(screen.getByRole('alert')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(list.refetch).toHaveBeenCalledTimes(1);
  });
});
