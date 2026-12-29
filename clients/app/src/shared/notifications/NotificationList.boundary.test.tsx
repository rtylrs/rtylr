import path from 'node:path';
import React from 'react';
import { act, fireEvent, render, screen, within } from '@testing-library/react';
import { describe, it, expect, vi, beforeAll, beforeEach } from 'vitest';
import i18next from 'i18next';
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
  body: 'Private words of the comment',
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
const calls = vi.hoisted(() => ({
  done: vi.fn(),
  manyRead: vi.fn(),
  report: vi.fn(),
  drawn: [] as string[],
}));

vi.mock('./reportFailedRow', () => ({ reportFailedRow: calls.report }));
vi.mock('../../modules/flow/shared/lib/clients', () => ({ taskV2: { addComment: vi.fn() } }));
vi.mock('../hooks/queries/useNotificationPreferences', () => ({
  useNotificationPreferences: () => ({ data: undefined }),
  useSnoozeNotification: () => ({ mutate: vi.fn() }),
  useMuteNotification: () => ({ mutate: vi.fn() }),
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
  useMarkNotificationsRead: () => ({ mutate: calls.manyRead }),
  useMarkNotificationDone: () => ({ mutate: calls.done }),
  useBulkNotifications: () => ({ mutate: vi.fn(), isPending: false }),
}));

// A row that cannot be drawn, whatever the reason.
vi.mock('./NotificationRow', () => ({
  NotificationRow: ({ notification }: { notification: Notification }) => {
    calls.drawn.push(notification.id);
    if (notification.title === 'broken') throw new Error('This row cannot be drawn');
    return <div role="listitem">{notification.subjectTitle}</div>;
  },
}));

import { NotificationList } from './NotificationList';

const locales = path.resolve(import.meta.dirname, '../../locales');
// Each row is about its own task, so the list does not fold them into one.
const good = (id: string, subjectTitle: string): Notification => ({
  ...base,
  id,
  subjectId: `4${id}`,
  subjectTitle,
});
const bad = (patch: Partial<Notification> = {}): Notification => ({
  ...base,
  id: '2',
  subjectId: '42',
  subjectTitle: 'Count the till',
  title: 'broken',
  ...patch,
});
const around = (middle: Notification) => [
  good('3', 'Print the menus'),
  middle,
  good('1', 'Order winter stock'),
];
const texts = () => screen.getAllByRole('listitem').map((row) => row.textContent);

beforeEach(() => {
  // React reports the caught error on the console; that is expected here.
  vi.spyOn(console, 'error').mockImplementation(() => undefined);
  calls.done.mockClear();
  calls.manyRead.mockClear();
  calls.report.mockClear();
  calls.drawn.length = 0;
});

describe.each([
  ['en', 'This notification can’t be shown.'],
  ['ar', 'تعذّر عرض هذا الإشعار.'],
  ['fr', 'Impossible d’afficher cette notification.'],
])('a notification row that cannot be drawn, in %s', (language, line) => {
  beforeAll(() => initTestI18nFrom(locales, language));

  it('leaves the other rows in place and says so in its own place', () => {
    pages.list = around(bad({ read: true }));
    render(<NotificationList />);
    expect(texts()).toEqual(['Print the menus', line, 'Order winter stock']);
  });
});

describe('a notification row that cannot be drawn', () => {
  beforeAll(() => initTestI18nFrom(locales, 'en'));
  const LINE = 'This notification can’t be shown.';

  it('is drawn again once its data is corrected', () => {
    pages.list = around(bad({ read: true }));
    const { rerender } = render(<NotificationList />);
    expect(texts()).toContain(LINE);

    pages.list = around(bad({ read: true, title: 'Commented' }));
    rerender(<NotificationList />);
    expect(texts()).toEqual(['Print the menus', 'Count the till', 'Order winter stock']);
  });

  it('is not tried again while its data stays the same', () => {
    pages.list = around(bad({ read: true }));
    const { rerender } = render(<NotificationList />);
    const tries = calls.drawn.filter((id) => id === '2').length;

    rerender(<NotificationList />);
    rerender(<NotificationList />);
    expect(calls.drawn.filter((id) => id === '2')).toHaveLength(tries);
    expect(texts()).toContain(LINE);
  });

  it('is tried again in another language', async () => {
    pages.list = around(bad({ read: true }));
    render(<NotificationList />);
    const tries = calls.drawn.filter((id) => id === '2').length;

    await act(() => i18next.changeLanguage('fr'));
    expect(calls.drawn.filter((id) => id === '2').length).toBeGreaterThan(tries);
    await act(() => i18next.changeLanguage('en'));
  });

  it('is tried once for each new copy of the same bad data', () => {
    pages.list = around(bad({ read: true }));
    const { rerender } = render(<NotificationList />);
    const first = calls.drawn.filter((id) => id === '2').length;

    const tries: number[] = [];
    for (let copy = 0; copy < 4; copy += 1) {
      const before = calls.drawn.filter((id) => id === '2').length;
      pages.list = around(bad({ read: true }));
      rerender(<NotificationList />);
      tries.push(calls.drawn.filter((id) => id === '2').length - before);
    }
    // React draws a failing row as often each time as it did the first time.
    expect(tries).toEqual([first, first, first, first]);
    expect(texts()).toContain(LINE);
  });

  it('is reported once, however often it fails', () => {
    pages.list = around(bad({ read: true }));
    const { rerender } = render(<NotificationList />);
    pages.list = around(bad({ read: true, body: 'Other private words' }));
    rerender(<NotificationList />);

    expect(calls.report).toHaveBeenCalledTimes(1);
    const [error, notification] = calls.report.mock.calls[0];
    expect(error).toBeInstanceOf(Error);
    expect(notification).toMatchObject({ id: '2', eventType: 'flow.task.commented' });
  });

  it('does not take focus from where the reader is typing when another try fails', () => {
    pages.list = around(bad({ read: true }));
    const { rerender } = render(
      <>
        <input aria-label="Search" />
        <NotificationList triage />
      </>
    );
    fireEvent.keyDown(document, { key: 'j' });
    fireEvent.keyDown(document, { key: 'j' });
    const search = screen.getByRole('textbox', { name: 'Search' });
    search.focus();

    pages.list = around(bad({ read: true }));
    rerender(
      <>
        <input aria-label="Search" />
        <NotificationList triage />
      </>
    );
    expect(search).toHaveFocus();
    const failed = screen.getByText(LINE).closest('[role="listitem"]') as HTMLElement;
    expect(failed).toHaveAttribute('aria-current', 'true');
  });

  it('shows where the keyboard is, as any other row does', () => {
    pages.list = around(bad({ read: true }));
    render(<NotificationList triage />);
    fireEvent.keyDown(document, { key: 'j' });
    fireEvent.keyDown(document, { key: 'j' });

    const failed = screen.getByText(LINE).closest('[role="listitem"]') as HTMLElement;
    expect(failed).toHaveAttribute('aria-current', 'true');
    expect(failed).toHaveAttribute('tabindex', '0');
    expect(failed).toHaveClass('is-active');
    expect(failed).toHaveFocus();

    fireEvent.keyDown(document, { key: 'j' });
    expect(failed).not.toHaveAttribute('aria-current');
    expect(failed).toHaveAttribute('tabindex', '-1');
  });

  it('can be marked done when it waits for the reader', () => {
    pages.list = [bad({ needsAction: true })];
    render(<NotificationList touch />);
    const failed = screen.getByText(LINE).closest('[role="listitem"]') as HTMLElement;

    fireEvent.click(within(failed).getByRole('button', { name: 'Done' }));
    expect(calls.done).toHaveBeenCalledWith('2');
  });

  it('can be marked read when it is unread', () => {
    pages.list = around(bad());
    render(<NotificationList touch />);
    const failed = screen.getByText(LINE).closest('[role="listitem"]') as HTMLElement;

    fireEvent.click(within(failed).getByRole('button', { name: 'Mark as read' }));
    expect(calls.manyRead).toHaveBeenCalledWith(['2']);
  });

  it('offers nothing to press when it is read and waits for nobody', () => {
    pages.list = around(bad({ read: true }));
    render(<NotificationList touch />);
    const failed = screen.getByText(LINE).closest('[role="listitem"]') as HTMLElement;
    expect(within(failed).queryByRole('button')).toBeNull();
  });
});
