import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { z } from 'zod';
import { notificationClient } from '../../lib/clients';
import { notificationSchema } from '../../schemas/notifications';

export type { Notification } from '../../schemas/notifications';
type Notification = z.infer<typeof notificationSchema>;

type NotificationPage = {
  notifications: Notification[];
  nextCursor: string;
};

const parseNotificationPage = (res: unknown): NotificationPage => {
  const source = res && typeof res === 'object' ? (res as Record<string, unknown>) : {};
  return {
    notifications: z.array(notificationSchema).parse(source.notifications ?? []),
    nextCursor:
      typeof source.nextCursor === 'string'
        ? source.nextCursor
        : typeof source.next_cursor === 'string'
          ? source.next_cursor
          : '',
  };
};

type PagesData = { pages: NotificationPage[]; pageParams: unknown[] };

type MutationContext = {
  prev: Notification[] | undefined;
  prevPages: [readonly unknown[], PagesData | undefined][];
};

// The Flow sidebar badge reads Flow's own endpoint, so a change made here has
// to refresh it too.
const FLOW_NOTIFICATIONS_KEY = ['flow-notifications'] as const;

/** Narrows the list; every field is optional. */
export type NotificationFilter = {
  /** assigned, mentioned, commented, status_changed or due_soon. */
  kind?: string;
  unread?: boolean;
  /** The Done history: requests handled in the last 30 days. */
  done?: boolean;
};

const filterKey = (filter: NotificationFilter = {}) =>
  `${filter.kind ?? ''}|${filter.unread ? 'unread' : ''}|${filter.done ? 'done' : ''}`;

export const notificationPagesKey = (app?: string, filter?: NotificationFilter) =>
  ['notifications', 'pages', app ?? 'all', filterKey(filter)] as const;

const snapshotPages = (
  qc: ReturnType<typeof useQueryClient>
): [readonly unknown[], PagesData | undefined][] =>
  qc.getQueriesData<PagesData>({ queryKey: ['notifications', 'pages'] });

const restorePages = (
  qc: ReturnType<typeof useQueryClient>,
  prevPages: [readonly unknown[], PagesData | undefined][]
) => {
  for (const [key, data] of prevPages) {
    qc.setQueryData(key, data);
  }
};

/** Applies `change` to every cached copy of the notifications it selects. */
const patchCached = (
  qc: ReturnType<typeof useQueryClient>,
  select: (n: Notification) => boolean,
  change: Partial<Notification>
) => {
  const apply = (n: Notification) => (select(n) ? { ...n, ...change } : n);
  qc.setQueryData<Notification[]>(['notifications'], (old) => old?.map(apply));
  qc.setQueriesData<PagesData>({ queryKey: ['notifications', 'pages'] }, (old) =>
    old
      ? {
          ...old,
          pages: old.pages.map((page) => ({
            ...page,
            notifications: page.notifications.map(apply),
          })),
        }
      : old
  );
};

export const useNotifications = () => {
  return useQuery<Notification[]>({
    queryKey: ['notifications'],
    queryFn: async () => {
      const res = await notificationClient.listNotifications({});
      const notifications = Array.isArray(res) ? res : (res?.notifications ?? []);
      return z.array(notificationSchema).parse(notifications);
    },
    refetchOnWindowFocus: true,
    // Outside Flow the shell has no live socket; a quiet minute-long poll
    // keeps the bell count honest without pop-ups.
    refetchInterval: 60_000,
  });
};

/** Pages of the reader's notifications, newest first; `app` and `filter` narrow them. */
export const useNotificationPages = (app?: string, filter: NotificationFilter = {}) => {
  return useInfiniteQuery<NotificationPage>({
    queryKey: notificationPagesKey(app, filter),
    initialPageParam: '',
    queryFn: async ({ pageParam }) => {
      return parseNotificationPage(
        await notificationClient.listNotifications({
          limit: 100,
          cursor: typeof pageParam === 'string' && pageParam ? pageParam : undefined,
          ...(app ? { app } : {}),
          ...(filter.kind ? { kind: filter.kind } : {}),
          ...(filter.unread ? { unread: true } : {}),
          ...(filter.done ? { done: true } : {}),
        })
      );
    },
    getNextPageParam: (lastPage) => lastPage.nextCursor || undefined,
    refetchOnWindowFocus: true,
  });
};

const useOptimisticNotificationMutation = <TVars>(
  mutationFn: (vars: TVars) => Promise<unknown>,
  select: (vars: TVars) => (n: Notification) => boolean,
  change: Partial<Notification>
) => {
  const qc = useQueryClient();
  return useMutation<unknown, Error, TVars, MutationContext>({
    mutationFn,
    onMutate: async (vars) => {
      await qc.cancelQueries({ queryKey: ['notifications'] });
      const prev = qc.getQueryData<Notification[]>(['notifications']);
      const prevPages = snapshotPages(qc);
      patchCached(qc, select(vars), change);
      return { prev, prevPages };
    },
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) qc.setQueryData(['notifications'], ctx.prev);
      if (ctx?.prevPages) restorePages(qc, ctx.prevPages);
    },
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: ['notifications'] });
      void qc.invalidateQueries({ queryKey: FLOW_NOTIFICATIONS_KEY });
    },
  });
};

export const useMarkNotificationRead = () =>
  useOptimisticNotificationMutation(
    async (id: string) => {
      await notificationClient.markNotificationRead({ id });
      return id;
    },
    (id) => (n) => n.id === id,
    { read: true }
  );

/** Marks several notifications read at once, for a folded row. */
export const useMarkNotificationsRead = () =>
  useOptimisticNotificationMutation(
    async (ids: string[]) => {
      await Promise.all(ids.map((id) => notificationClient.markNotificationRead({ id })));
    },
    (ids) => (n) => ids.includes(n.id),
    { read: true }
  );

/** Done: the reader handled a "Needs you" item. It also counts as read. */
export const useMarkNotificationDone = () =>
  useOptimisticNotificationMutation(
    async (id: string) => {
      await notificationClient.markNotificationDone({ id });
    },
    (id) => (n) => n.id === id,
    { read: true, done: true }
  );

export const useMarkAllNotificationsRead = () =>
  useOptimisticNotificationMutation<void>(
    async () => {
      await notificationClient.markAllRead({});
    },
    () => () => true,
    { read: true }
  );

export type BulkAction = 'read' | 'unread' | 'done' | 'snooze';

/** Removes rows from every cached list, for snooze. */
const dropCached = (qc: ReturnType<typeof useQueryClient>, ids: string[]) => {
  qc.setQueryData<Notification[]>(['notifications'], (old) =>
    old?.filter((n) => !ids.includes(n.id))
  );
  qc.setQueriesData<PagesData>({ queryKey: ['notifications', 'pages'] }, (old) =>
    old
      ? {
          ...old,
          pages: old.pages.map((page) => ({
            ...page,
            notifications: page.notifications.filter((n) => !ids.includes(n.id)),
          })),
        }
      : old
  );
};

/**
 * One action on up to 200 notifications at once. Read, unread and done show
 * straight away; snoozed rows leave the list.
 */
export const useBulkNotifications = () => {
  const qc = useQueryClient();
  return useMutation<
    unknown,
    Error,
    { action: BulkAction; ids: string[]; until?: Date },
    MutationContext
  >({
    mutationFn: ({ action, ids, until }) =>
      notificationClient.bulkNotifications({
        action,
        ids,
        ...(until ? { until: until.toISOString() } : {}),
      }),
    onMutate: async ({ action, ids }) => {
      await qc.cancelQueries({ queryKey: ['notifications'] });
      const prev = qc.getQueryData<Notification[]>(['notifications']);
      const prevPages = snapshotPages(qc);
      const selected = (n: Notification) => ids.includes(n.id);
      if (action === 'snooze') dropCached(qc, ids);
      else if (action === 'read') patchCached(qc, selected, { read: true });
      else if (action === 'unread') patchCached(qc, selected, { read: false });
      else {
        patchCached(qc, (n) => selected(n) && n.needsAction, { read: true, done: true });
        patchCached(qc, (n) => selected(n) && !n.needsAction, { read: true });
      }
      return { prev, prevPages };
    },
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) qc.setQueryData(['notifications'], ctx.prev);
      if (ctx?.prevPages) restorePages(qc, ctx.prevPages);
    },
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: ['notifications'] });
      void qc.invalidateQueries({ queryKey: FLOW_NOTIFICATIONS_KEY });
    },
  });
};
