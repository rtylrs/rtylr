import path from 'node:path';
import React from 'react';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  Outlet,
  RouterProvider,
} from '@tanstack/react-router';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';

type ServerRow = {
  id: string;
  app: string;
  eventType: string;
  subjectTitle: string;
  needsAction: boolean;
  done: boolean;
  read: boolean;
  snoozed: boolean;
};

type ListRequest = {
  limit?: number;
  cursor?: string;
  app?: string;
  kind?: string;
  unread?: boolean;
  done?: boolean;
  needsYou?: boolean;
};

// The server's side of the contract: newest first, filtered, then paged.
const server = vi.hoisted(() => ({
  rows: [] as ServerRow[],
  failing: false,
  find(id: string) {
    const row = server.rows.find((r) => r.id === id);
    if (!row) throw new Error(`no row ${id}`);
    return row;
  },
  async list(req: ListRequest) {
    if (server.failing) throw new Error('offline');
    const matching = server.rows.filter(
      (r) =>
        !r.snoozed &&
        (!req.app || r.app === req.app) &&
        (!req.kind || r.eventType.endsWith(`.${req.kind}`)) &&
        (!req.unread || !r.read) &&
        (!req.done || (r.needsAction && r.done)) &&
        (!req.needsYou || (r.needsAction && !r.done))
    );
    const from = Number(req.cursor ?? 0);
    const to = from + (req.limit ?? 100);
    return {
      notifications: matching.slice(from, to).map((r) => ({
        id: r.id,
        app: r.app,
        type: 'info',
        title: 'Update',
        createdAt: '2026-11-29T10:00:00Z',
        eventType: r.eventType,
        actorId: '7',
        actorName: 'Rana Haddad',
        subjectType: 'task',
        subjectId: r.subjectTitle,
        subjectTitle: r.subjectTitle,
        // The wire leaves out false and zero.
        ...(r.needsAction ? { needsAction: true } : {}),
        ...(r.done ? { done: true } : {}),
        ...(r.read ? { read: true } : {}),
      })),
      ...(to < matching.length ? { nextCursor: String(to) } : {}),
      ...(req.needsYou && matching.length > 0 ? { needsYouCount: matching.length } : {}),
    };
  },
}));

vi.mock('../../shared/lib/clients', () => ({
  notificationClient: {
    listNotifications: (req: ListRequest) => server.list(req),
    markNotificationRead: async ({ id }: { id: string }) => {
      server.find(id).read = true;
    },
    markNotificationDone: async ({ id }: { id: string }) => {
      Object.assign(server.find(id), { done: true, read: true });
    },
    snoozeNotification: async ({ id, until }: { id: string; until: string }) => {
      server.find(id).snoozed = until !== '';
    },
    bulkNotifications: async ({ action, ids }: { action: string; ids: string[] }) => {
      for (const id of ids) {
        const row = server.find(id);
        if (action === 'done') Object.assign(row, { done: row.needsAction, read: true });
        if (action === 'snooze') row.snoozed = true;
      }
    },
    getPreferences: async () => ({}),
  },
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('../../modules/flow/shared/lib/clients', () => ({ taskV2: { addComment: vi.fn() } }));

import Notifications from './Notifications';
import { notificationsSearchSchema } from './views';

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales')));

let nextId = 0;
const row = (
  subjectTitle: string,
  eventType = 'flow.task.assigned',
  patch: Partial<ServerRow> = {}
): ServerRow => ({
  id: String(++nextId),
  app: eventType.split('.')[0],
  eventType,
  subjectTitle,
  needsAction: /assigned|mentioned|requested/.test(eventType),
  done: false,
  read: false,
  snoozed: false,
  ...patch,
});

const updates = (count: number) =>
  Array.from({ length: count }, () => row('Busy task', 'flow.task.status_changed'));

beforeEach(() => {
  server.rows = [];
  server.failing = false;
});

async function open(address = '/notifications') {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: 300_000 } },
  });
  const root = createRootRoute({ component: Outlet });
  const business = createRoute({ getParentRoute: () => root, id: 'business', component: Outlet });
  const page = createRoute({
    getParentRoute: () => business,
    path: '/notifications',
    validateSearch: notificationsSearchSchema,
    component: Notifications,
  });
  const history = createMemoryHistory({ initialEntries: [address] });
  const router = createRouter({
    routeTree: root.addChildren([business.addChildren([page])]),
    history,
  });
  render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router as never} />
    </QueryClientProvider>
  );
  await screen.findByRole('tablist');
  await waitFor(() => expect(document.querySelector('[aria-busy="true"]')).toBeNull());
  return { client, history, router };
}

const tab = (name: string) => screen.getByRole('tab', { name });
const openTab = async (name: string) => {
  fireEvent.click(tab(name));
  await waitFor(() => expect(tab(name)).toHaveAttribute('aria-selected', 'true'));
  await waitFor(() => expect(document.querySelector('[aria-busy="true"]')).toBeNull());
};
const needsHeading = () => screen.findByRole('heading', { name: /^Needs you/ });
const key = (k: string) => fireEvent.keyDown(document.body, { key: k });

describe('The "Needs you" filter', () => {
  it('finds an old item behind a page of newer updates, and every count agrees', async () => {
    server.rows = [row('New task'), ...updates(120), row('Forgotten leave', 'hr.leave.requested')];
    await open();

    // At the top of All, before anything more is loaded.
    const section = (await needsHeading()).closest('section') as HTMLElement;
    expect(within(section).getByText(/Forgotten leave/)).toBeInTheDocument();
    expect(await needsHeading()).toHaveTextContent('Needs you2');
    expect(screen.getByText(/2 waiting for you/)).toBeInTheDocument();
    // Its app is offered too, though only updates from Work are loaded.
    expect(screen.getByRole('option', { name: 'HR' })).toBeInTheDocument();

    await openTab('Needs you');
    expect(await needsHeading()).toHaveTextContent('Needs you2');
    expect(screen.getAllByRole('listitem')).toHaveLength(2);
    expect(screen.queryByRole('heading', { name: 'Updates' })).not.toBeInTheDocument();
  });

  it('pages on its own and counts what is not loaded yet', async () => {
    // By text: looking up a hundred rows by role is slow enough to time out on a busy machine.
    const shownTasks = () => screen.getAllByText(/^Task \d+$/);
    server.rows = Array.from({ length: 103 }, (_, i) => row(`Task ${i}`));
    await open('/notifications?view=needsYou');

    expect(await needsHeading()).toHaveTextContent('Needs you103');
    expect(screen.getByText(/103 waiting for you/)).toBeInTheDocument();
    expect(shownTasks()).toHaveLength(100);

    fireEvent.click(screen.getByText('Load more'));
    await waitFor(() => expect(shownTasks()).toHaveLength(103));
    expect(screen.queryByText('Load more')).not.toBeInTheDocument();
  });

  it('keeps an item that was only read, and lets go of one that is done', async () => {
    server.rows = [row('Read task', 'flow.task.assigned', { read: true }), row('Other task')];
    await open('/notifications?view=needsYou');
    expect(await needsHeading()).toHaveTextContent('Needs you2');

    key('j');
    key('e');
    await waitFor(() => expect(screen.queryByText(/Read task/)).not.toBeInTheDocument());
    expect(await needsHeading()).toHaveTextContent('Needs you1');
    expect(await screen.findByText(/1 waiting for you/)).toBeInTheDocument();
    expect(server.rows[0].done).toBe(true);
  });

  it('lets go of an item that was finished in another tab', async () => {
    server.rows = [row('Finished elsewhere'), row('Still open')];
    const { client } = await open('/notifications?view=needsYou');
    expect(await needsHeading()).toHaveTextContent('Needs you2');

    // What the live channel does when the server says something changed.
    server.rows[0].done = true;
    await act(() => client.invalidateQueries({ queryKey: ['notifications'] }));

    await waitFor(() => expect(screen.queryByText(/Finished elsewhere/)).not.toBeInTheDocument());
    expect(await needsHeading()).toHaveTextContent('Needs you1');
    expect(screen.getByText(/1 waiting for you/)).toBeInTheDocument();
  });

  it('finishes several at once and then says nothing is waiting', async () => {
    server.rows = [row('One'), row('Two')];
    await open('/notifications?view=needsYou');
    await needsHeading();

    key('j');
    key('x');
    fireEvent.click(screen.getByRole('button', { name: 'Select all 2' }));
    fireEvent.click(within(screen.getByRole('toolbar')).getByRole('button', { name: 'Done' }));

    expect(await screen.findByText('Nothing is waiting for you.')).toBeInTheDocument();
    expect(screen.getByText(/0 waiting for you/)).toBeInTheDocument();
    expect(server.rows.every((r) => r.done)).toBe(true);
  });

  it('drops a snoozed item from the list and the count', async () => {
    server.rows = [row('Later'), row('Now')];
    await open('/notifications?view=needsYou');
    await needsHeading();

    key('j');
    key('s');
    fireEvent.click(await screen.findByRole('button', { name: /Tomorrow/ }));
    await waitFor(() => expect(screen.queryByText(/Later/)).not.toBeInTheDocument());
    expect(await needsHeading()).toHaveTextContent('Needs you1');
  });

  it('works with "Unread only" and with one app, without claiming nothing waits', async () => {
    server.rows = [
      row('Read task', 'flow.task.assigned', { read: true }),
      row('Leave', 'hr.leave.requested', { read: true }),
    ];
    await open('/notifications?view=needsYou');
    fireEvent.change(screen.getByLabelText('App'), { target: { value: 'hr' } });
    await waitFor(() => expect(screen.getAllByRole('listitem')).toHaveLength(1));
    expect(await needsHeading()).toHaveTextContent('Needs you1');
    // The header still sums up every app.
    expect(screen.getByText(/2 waiting for you/)).toBeInTheDocument();

    fireEvent.click(screen.getByLabelText('Unread only'));
    expect(await screen.findByText('Nothing matches this filter.')).toBeInTheDocument();
    expect(screen.queryByText('Nothing is waiting for you.')).not.toBeInTheDocument();
  });

  it('keeps job applications under Recruit, so that app can be chosen', async () => {
    server.rows = [
      row('Task'),
      row('Barista', 'recruit.application.received', { needsAction: true }),
    ];
    await open('/notifications?view=needsYou');
    fireEvent.change(screen.getByLabelText('App'), { target: { value: 'recruit' } });
    await waitFor(() => expect(screen.getAllByRole('listitem')).toHaveLength(1));
    expect(screen.getByText('Barista')).toBeInTheDocument();
  });

  it('says the list failed instead of that nothing waits', async () => {
    server.failing = true;
    await open('/notifications?view=needsYou');
    expect(await screen.findByRole('alert')).toHaveTextContent('Couldn’t load notifications');

    server.failing = false;
    server.rows = [row('Back again')];
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByText(/Back again/)).toBeInTheDocument();
  });
});

describe('The "Comments" filter', () => {
  it('lists comments only', async () => {
    server.rows = [
      row('Commented task', 'flow.task.commented'),
      row('Mentioned task', 'flow.task.mentioned'),
      row('Moved task', 'flow.task.status_changed'),
    ];
    await open();
    await openTab('Comments');

    await waitFor(() => expect(screen.getAllByRole('listitem')).toHaveLength(1));
    expect(screen.getByText(/Commented task/)).toBeInTheDocument();
  });

  it('has its own empty text', async () => {
    await open('/notifications?view=commented');
    expect(
      await screen.findByText(
        'No comments on tasks you follow. Comments that mention you are under Mentions.'
      )
    ).toBeInTheDocument();
  });
});

describe('The page’s address', () => {
  it('keeps the filters, and Back returns to the list before', async () => {
    server.rows = [row('Task'), row('Commented task', 'flow.task.commented')];
    const { history, router } = await open();

    await openTab('Needs you');
    expect(router.state.location.search).toEqual({ view: 'needsYou' });
    fireEvent.click(screen.getByLabelText('Unread only'));
    await waitFor(() =>
      expect(router.state.location.search).toEqual({ view: 'needsYou', unread: true })
    );
    await openTab('Comments');
    expect(router.state.location.search).toEqual({ view: 'commented', unread: true });

    act(() => history.back());
    await waitFor(() => expect(tab('Needs you')).toHaveAttribute('aria-selected', 'true'));
    expect(screen.getByLabelText('Unread only')).toBeChecked();

    await openTab('All');
    expect(router.state.location.search).toEqual({ unread: true });
  });

  it('opens on the filter it names, and shows everything when it makes no sense', async () => {
    server.rows = [row('Task')];
    await open('/notifications?view=nonsense&unread=maybe&app=%25');
    expect(tab('All')).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByLabelText('Unread only')).not.toBeChecked();
    expect(screen.getAllByRole('listitem')).toHaveLength(1);
  });
});
