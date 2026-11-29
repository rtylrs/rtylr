import path from 'node:path';
import React from 'react';
import { render, screen, within } from '@testing-library/react';
import { describe, it, expect, vi, beforeAll } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import type { Notification } from '../schemas/notifications';

vi.mock('@tanstack/react-router', () => ({ useNavigate: () => vi.fn() }));

const base: Notification = {
  id: '10',
  read: false,
  type: 'info',
  title: 'Assigned to you',
  body: '',
  app: 'flow',
  createdAt: new Date(Date.now() - 5 * 60_000).toISOString(),
  eventType: 'flow.task.assigned',
  actorId: '7',
  actorName: 'رنا حداد',
  subjectType: 'task',
  subjectId: '41',
  subjectTitle: 'Order winter stock',
  contextLabel: 'Storefront',
  contextColor: '#0e4d3b',
  needsAction: true,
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

import { NotificationList } from './NotificationList';

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales'), 'ar'));

describe('NotificationList in Arabic', () => {
  it('phrases the sentence without a gendered verb and keeps the task name intact', () => {
    pages.list = [base];
    render(<NotificationList />);

    const needs = screen
      .getByRole('heading', { name: /^بانتظارك/ })
      .closest('section') as HTMLElement;
    expect(
      within(needs).getByText(
        (_, el) =>
          el?.tagName === 'BUTTON' &&
          el.textContent === 'مهمة مسندة إليك من رنا حداد: Order winter stock'
      )
    ).toBeInTheDocument();
    expect(within(needs).getByRole('button', { name: 'تم' })).toBeInTheDocument();
  });

  it('writes times with Western digits', () => {
    pages.list = [base];
    render(<NotificationList />);
    expect(document.querySelector('time')?.textContent).toMatch(/5/);
    expect(document.querySelector('time')?.textContent).not.toMatch(/[٠-٩]/);
  });

  it('uses the Arabic dual for two folded updates', () => {
    const update = (id: string): Notification => ({
      ...base,
      id,
      eventType: 'flow.task.commented',
      needsAction: false,
      body: `تعليق ${id}`,
    });
    pages.list = [update('3'), update('2'), update('1')];
    render(<NotificationList />);
    expect(screen.getByText('+ تحديثان آخران')).toBeInTheDocument();
  });
});
