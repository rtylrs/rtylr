import { z } from 'zod';
import type { NotificationFilter } from '../../shared/hooks/queries/useNotifications';

/** The notifications page's filter tabs. */
export const VIEWS = ['all', 'needsYou', 'mentioned', 'assigned', 'commented', 'done'] as const;
export type View = (typeof VIEWS)[number];

/**
 * The filters, as the page's address keeps them, so a link, a reload and Back
 * all return to the same list. Anything unknown falls back to everything.
 */
export const notificationsSearchSchema = z.object({
  view: z.enum(VIEWS).optional().catch(undefined),
  unread: z.literal(true).optional().catch(undefined),
  app: z
    .string()
    .regex(/^[a-z]{1,32}$/)
    .optional()
    .catch(undefined),
});
export type NotificationsSearch = z.infer<typeof notificationsSearchSchema>;

/** What the list asks the server for in each view. */
export function filterFor(view: View, unreadOnly: boolean): NotificationFilter {
  if (view === 'done') return { done: true };
  const unread = unreadOnly || undefined;
  if (view === 'needsYou') return { needsYou: true, unread };
  return { kind: view === 'all' ? undefined : view, unread };
}

/** Keyboard shortcuts, as the help dialog lists them. */
export const SHORTCUTS: { keys: string[]; label: string }[] = [
  { keys: ['j', 'k'], label: 'move' },
  { keys: ['Enter'], label: 'open' },
  { keys: ['e'], label: 'done' },
  { keys: ['u'], label: 'unread' },
  { keys: ['s'], label: 'snooze' },
  { keys: ['r'], label: 'reply' },
  { keys: ['x'], label: 'select' },
  { keys: ['Esc'], label: 'clear' },
  { keys: ['?'], label: 'help' },
];
