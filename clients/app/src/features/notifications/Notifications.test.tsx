import path from 'node:path';
import i18next from 'i18next';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import React, { useSyncExternalStore } from 'react';
import { render, screen, fireEvent, within, waitFor } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach, beforeAll, afterEach } from 'vitest';
import type { Notification } from '../../shared/schemas/notifications';
import type { NotificationsSearch } from './views';

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

// The page keeps its filters in the address; this stands in for it.
const address = vi.hoisted(() => ({
  search: {} as NotificationsSearch,
  listeners: new Set<() => void>(),
}));
const navigate = (options: { to: string; search?: NotificationsSearch }) => {
  navigateMock(options);
  if (options.to !== '/notifications') return;
  address.search = options.search ?? {};
  address.listeners.forEach((notify) => notify());
};
vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => navigate,
  useSearch: () =>
    useSyncExternalStore(
      (notify) => {
        address.listeners.add(notify);
        return () => address.listeners.delete(notify);
      },
      () => address.search
    ),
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
  actorId: undefined,
  subjectId: undefined,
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
const pauseMock = vi.hoisted(() => vi.fn());
const bulkMock = vi.hoisted(() => vi.fn());
const addCommentMock = vi.hoisted(() => vi.fn());
const pagesArgs = vi.hoisted(() => [] as unknown[][]);
const prefs = vi.hoisted(() => ({ pausedUntil: null as Date | null }));
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));

vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../modules/flow/shared/lib/clients', () => ({
  taskV2: { addComment: addCommentMock },
}));
vi.mock('../../shared/hooks/queries/useNotificationPreferences', () => ({
  useNotificationPreferences: () => ({
    data: { delivery: { timezone: 'Asia/Beirut' }, pausedUntil: prefs.pausedUntil },
  }),
  usePauseNotifications: () => ({ mutate: pauseMock, isPending: false }),
  useSnoozeNotification: () => ({ mutate: snoozeMock }),
  useMuteNotification: () => ({ mutate: muteMock }),
  useUnmute: () => ({ mutate: vi.fn() }),
}));

vi.mock('../../shared/hooks/queries/useNotifications', () => ({
  useNotifications: () => ({ data: [] }),
  useNotificationPages: (...args: unknown[]) => {
    pagesArgs.push(args);
    const needsYou = Boolean((args[1] as { needsYou?: boolean } | undefined)?.needsYou);
    return {
      data: notificationsData.pages,
      isLoading: notificationsData.isLoading,
      isError: notificationsData.isError,
      fetchNextPage: vi.fn(),
      hasNextPage: false,
      isFetchingNextPage: false,
      refetch: needsYou ? vi.fn() : notificationsData.refetch,
    };
  },
  useBulkNotifications: () => ({ mutate: bulkMock, isPending: false }),
  useMarkNotificationRead: () => ({ mutate: markReadMock }),
  useMarkNotificationsRead: () => ({ mutate: markManyReadMock }),
  useMarkNotificationDone: () => ({ mutate: markDoneMock }),
  useMarkAllNotificationsRead: () => ({ mutate: vi.fn() }),
}));

import Notifications, { resolveNotificationTarget } from './Notifications';

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales')));

// Monday 30 November 2026, 12:00 in Beirut (UTC+2).
const NOW = new Date('2026-11-30T10:00:00Z');

beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  notificationsData.pages = undefined;
  notificationsData.isLoading = false;
  notificationsData.isError = false;
  pagesArgs.length = 0;
  address.search = {};
  prefs.pausedUntil = null;
});

afterEach(() => {
  vi.useRealTimers();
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
  it('shows no counts until the list has loaded', () => {
    notificationsData.isLoading = true;
    const { unmount } = render(<Notifications />);
    expect(screen.queryByText(/unread/)).not.toBeInTheDocument();
    unmount();

    setPages([]);
    notificationsData.isLoading = false;
    render(<Notifications />);
    expect(
      screen.getByText(i18next.t('notifications.summary', { unread: 0, waiting: 0 }))
    ).toBeInTheDocument();
  });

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

  it('snoozes a notification to tomorrow at 9:00 in the reader’s zone', () => {
    setPages([comment('20', 'Looks good')]);
    render(<Notifications />);

    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.more') }));
    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.snooze') }));
    const menu = screen.getByRole('dialog', { name: i18next.t('notifications.snoozeUntil') });
    // It is still today at noon, so "Later today" is offered.
    expect(within(menu).getByRole('button', { name: /Later today/ })).toBeInTheDocument();
    fireEvent.click(within(menu).getByRole('button', { name: /Tomorrow/ }));

    expect(snoozeMock).toHaveBeenCalledWith(
      { id: '20', until: new Date('2026-12-01T07:00:00Z') },
      expect.any(Object)
    );
    expect(navigateMock).not.toHaveBeenCalled();
    expect(markReadMock).not.toHaveBeenCalled();
  });

  it('snoozes to a picked time, and refuses one more than 30 days out', () => {
    setPages([comment('20', 'Looks good')]);
    render(<Notifications />);

    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.more') }));
    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.snooze') }));
    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.time.pick') }));
    const input = screen.getByLabelText(i18next.t('notifications.time.pick'));

    fireEvent.change(input, { target: { value: '2027-03-01T09:00' } });
    fireEvent.click(
      screen.getAllByRole('button', { name: i18next.t('notifications.snooze') }).at(-1)!
    );
    expect(snoozeMock).not.toHaveBeenCalled();
    expect(screen.getByText(i18next.t('notifications.time.invalid'))).toBeInTheDocument();

    fireEvent.change(input, { target: { value: '2026-12-02T18:30' } });
    fireEvent.click(
      screen.getAllByRole('button', { name: i18next.t('notifications.snooze') }).at(-1)!
    );
    expect(snoozeMock).toHaveBeenCalledWith(
      { id: '20', until: new Date('2026-12-02T16:30:00Z') },
      expect.any(Object)
    );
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
      screen.getByRole('button', { name: i18next.t('notifications.snooze') })
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: i18next.t('notifications.mute.other') })
    ).not.toBeInTheDocument();
  });
});

const key = (k: string, target: Element | Document | Window = document.body) =>
  fireEvent.keyDown(target, { key: k });

const rowOf = (id: string) =>
  document.querySelector(`[data-notification-id="${id}"]`) as HTMLElement;

describe('Triage on the notifications page', () => {
  const list = () => [
    assignment(),
    comment('21', 'Newest note'),
    comment('20', 'Older note'),
    makeNotification({ id: '30', title: 'Stock is low', read: true }),
  ];

  it('moves with j and k and opens with Enter', () => {
    setPages(list());
    render(<Notifications />);

    key('j');
    expect(rowOf('10')).toHaveAttribute('aria-current', 'true');
    key('j');
    expect(rowOf('21')).toHaveAttribute('aria-current', 'true');
    key('k');
    expect(rowOf('10')).toHaveAttribute('aria-current', 'true');

    key('Enter', rowOf('10'));
    expect(navigateMock).toHaveBeenCalledWith({ to: '/flow/task/41' });
  });

  it('e marks a request done, or an update read, and moves on', () => {
    setPages(list());
    render(<Notifications />);

    key('j');
    key('e');
    expect(markDoneMock).toHaveBeenCalledWith('10');
    expect(rowOf('21')).toHaveAttribute('aria-current', 'true');
    key('e');
    // A folded row marks all of its updates read.
    expect(markManyReadMock).toHaveBeenCalledWith(['21', '20']);
  });

  it('u flips read and unread', () => {
    setPages(list());
    render(<Notifications />);

    key('j');
    key('j');
    key('j');
    key('u');
    expect(bulkMock).toHaveBeenCalledWith(
      { action: 'unread', ids: ['30'], until: undefined },
      expect.any(Object)
    );
  });

  it('x selects rows and the bar acts on all of them', () => {
    setPages(list());
    render(<Notifications />);

    key('j');
    key('x');
    key('j');
    key('x');
    const bar = screen.getByRole('toolbar', { name: i18next.t('notifications.bulk.label') });
    expect(bar).toHaveTextContent('2 selected');

    fireEvent.click(within(bar).getByRole('button', { name: i18next.t('notifications.markRead') }));
    expect(bulkMock).toHaveBeenCalledWith(
      { action: 'read', ids: ['10', '21', '20'], until: undefined },
      expect.any(Object)
    );

    fireEvent.click(within(bar).getByRole('button', { name: i18next.t('notifications.done') }));
    expect(bulkMock).toHaveBeenLastCalledWith(
      { action: 'done', ids: ['10', '21', '20'], until: undefined },
      expect.any(Object)
    );

    key('Escape');
    expect(screen.queryByRole('toolbar')).not.toBeInTheDocument();
  });

  it('selects with the checkbox too, and select all takes every row', () => {
    setPages(list());
    render(<Notifications />);

    fireEvent.click(within(rowOf('30')).getByRole('checkbox'));
    const bar = screen.getByRole('toolbar');
    fireEvent.click(within(bar).getByRole('button', { name: /Select all 3/ }));
    expect(bar).toHaveTextContent('3 selected');
    expect(navigateMock).not.toHaveBeenCalled();
  });

  it('snoozes the selection from the bar', () => {
    setPages(list());
    render(<Notifications />);

    fireEvent.click(within(rowOf('10')).getByRole('checkbox'));
    fireEvent.click(
      within(screen.getByRole('toolbar')).getByRole('button', {
        name: i18next.t('notifications.snooze'),
      })
    );
    fireEvent.click(screen.getByRole('button', { name: /Next Monday/ }));
    expect(bulkMock).toHaveBeenCalledWith(
      { action: 'snooze', ids: ['10'], until: new Date('2026-12-07T07:00:00Z') },
      expect.any(Object)
    );
  });

  it('ignores the keys while the reader is typing, and shows them on ?', () => {
    setPages(list());
    render(<Notifications />);

    const select = document.createElement('textarea');
    document.body.appendChild(select);
    key('j', select);
    key('e', select);
    expect(rowOf('10')).not.toHaveAttribute('aria-current');
    expect(markDoneMock).not.toHaveBeenCalled();
    select.remove();

    key('?');
    expect(
      screen.getByRole('dialog', { name: i18next.t('notifications.keys.title') })
    ).toBeInTheDocument();
  });

  it('runs before the app-wide keys and leaves the go-to chords alone', () => {
    setPages(list());
    render(<Notifications />);
    // The shell's own handler, as it listens: on document, after the page.
    const appWide = vi.fn((event: KeyboardEvent) => event.defaultPrevented);
    document.addEventListener('keydown', appWide);

    key('?');
    expect(appWide).toHaveLastReturnedWith(true);
    expect(
      screen.getByRole('dialog', { name: i18next.t('notifications.keys.title') })
    ).toBeInTheDocument();
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });

    key('j');
    key('g');
    key('s');
    // g s goes to settings; nothing here snoozed.
    expect(appWide).toHaveLastReturnedWith(false);
    expect(document.querySelector('.notif-time-menu')).toBeNull();
    document.removeEventListener('keydown', appWide);
  });

  it('keeps working after a checkbox was clicked', () => {
    setPages(list());
    render(<Notifications />);
    const unreadOnly = screen.getByLabelText(i18next.t('notifications.filters.unreadOnly'));
    fireEvent.click(unreadOnly);
    unreadOnly.focus();

    key('j', unreadOnly);
    expect(rowOf('10')).toHaveAttribute('aria-current', 'true');
    const box = within(rowOf('10')).getByRole('checkbox');
    box.focus();
    key('x', box);
    expect(screen.getByRole('toolbar')).toHaveTextContent('1 selected');
  });

  it('keeps working beside a banner, and stops while focus is in a dialog', () => {
    setPages(list());
    render(<Notifications />);
    const banner = document.createElement('div');
    banner.setAttribute('role', 'dialog');
    banner.setAttribute('aria-label', 'Cookie consent');
    const accept = document.createElement('button');
    banner.appendChild(accept);
    document.body.appendChild(banner);

    key('j');
    expect(rowOf('10')).toHaveAttribute('aria-current', 'true');

    accept.focus();
    key('j', accept);
    expect(rowOf('10')).toHaveAttribute('aria-current', 'true');
    banner.remove();
  });

  it('asks the server for the chosen view', () => {
    setPages(list());
    render(<Notifications />);
    const lastFilter = () => pagesArgs.filter((a) => a.length === 2).at(-1)?.[1];

    fireEvent.click(
      screen.getByRole('tab', { name: i18next.t('notifications.filters.mentioned') })
    );
    expect(lastFilter()).toEqual({ kind: 'mentioned', unread: undefined });

    fireEvent.click(screen.getByLabelText(i18next.t('notifications.filters.unreadOnly')));
    expect(lastFilter()).toEqual({ kind: 'mentioned', unread: true });

    fireEvent.click(screen.getByRole('tab', { name: i18next.t('notifications.filters.done') }));
    expect(lastFilter()).toEqual({ done: true });
    expect(
      screen.queryByLabelText(i18next.t('notifications.filters.unreadOnly'))
    ).not.toBeInTheDocument();
  });

  it('lists the Done history plainly, without Done buttons or snooze', () => {
    setPages([assignment({ done: true, read: true })]);
    render(<Notifications />);
    fireEvent.click(screen.getByRole('tab', { name: i18next.t('notifications.filters.done') }));

    expect(
      screen.getByRole('heading', { name: i18next.t('notifications.doneHistory') })
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.more') }));
    expect(
      screen.queryByRole('button', { name: i18next.t('notifications.snooze') })
    ).not.toBeInTheDocument();
  });

  it('offers the app filter only when there is more than one app', () => {
    setPages([assignment()]);
    const view = render(<Notifications />);
    expect(screen.queryByLabelText(i18next.t('notifications.filters.app'))).not.toBeInTheDocument();
    view.unmount();

    setPages([assignment(), makeNotification({ id: '30', app: 'pos' })]);
    render(<Notifications />);
    fireEvent.change(screen.getByLabelText(i18next.t('notifications.filters.app')), {
      target: { value: 'pos' },
    });
    expect(pagesArgs.filter((a) => a.length === 2).at(-1)?.[0]).toBe('pos');
  });
});

describe('Replying from a notification', () => {
  const mention = () =>
    comment('40', '@Karim can you check the printer?', {
      eventType: 'flow.task.mentioned',
      needsAction: true,
    });

  it('posts the reply on the task and marks the mention done', async () => {
    addCommentMock.mockResolvedValue({});
    setPages([mention()]);
    render(<Notifications />);

    key('j');
    key('r');
    const box = screen.getByLabelText('Reply to Rana Haddad');
    fireEvent.change(box, { target: { value: '  Yes, 80mm.  ' } });
    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.reply.send') }));

    await waitFor(() =>
      expect(addCommentMock).toHaveBeenCalledWith({ taskId: '42', content: 'Yes, 80mm.' })
    );
    await waitFor(() => expect(markDoneMock).toHaveBeenCalledWith('40'));
    expect(toastMock.success).toHaveBeenCalledWith(i18next.t('notifications.reply.sent'));
    expect(navigateMock).not.toHaveBeenCalled();
  });

  it('keeps the draft and says so when the reply fails', async () => {
    addCommentMock.mockRejectedValue(new Error('403'));
    setPages([comment('20', 'Looks good')]);
    render(<Notifications />);

    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.more') }));
    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.reply.button') }));
    const box = screen.getByLabelText('Reply to Rana Haddad');
    fireEvent.change(box, { target: { value: 'On it' } });
    fireEvent.keyDown(box, { key: 'Enter', ctrlKey: true });

    await waitFor(() =>
      expect(toastMock.error).toHaveBeenCalledWith(i18next.t('notifications.reply.failed'))
    );
    expect(box).toHaveValue('On it');
    expect(markReadMock).not.toHaveBeenCalled();
  });

  it('offers no reply for an assignment or a notice', () => {
    setPages([assignment(), makeNotification({ id: '30' })]);
    render(<Notifications />);
    for (const more of screen.getAllByRole('button', { name: i18next.t('notifications.more') })) {
      fireEvent.click(more);
    }
    expect(
      screen.queryByRole('button', { name: i18next.t('notifications.reply.button') })
    ).not.toBeInTheDocument();
    key('j');
    key('r');
    expect(screen.queryByRole('textbox')).not.toBeInTheDocument();
  });
});

describe('Pausing notifications', () => {
  it('pauses for an hour from the page', () => {
    setPages([assignment()]);
    render(<Notifications />);

    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.pause.button') }));
    fireEvent.click(screen.getByRole('button', { name: /For 1 hour/ }));
    expect(pauseMock).toHaveBeenCalledWith(new Date('2026-11-30T11:00:00Z'), expect.any(Object));
  });

  it('shows how long a pause runs, and resumes', () => {
    prefs.pausedUntil = new Date('2026-12-01T07:00:00Z');
    setPages([assignment()]);
    render(<Notifications />);

    expect(screen.getByRole('status')).toHaveTextContent(/Paused until Tue/);
    fireEvent.click(screen.getByRole('button', { name: i18next.t('notifications.pause.resume') }));
    expect(pauseMock).toHaveBeenCalledWith(null, expect.any(Object));
  });
});
