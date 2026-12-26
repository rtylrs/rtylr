import type { Notification } from '../schemas/notifications';

/** What a notification is about, as far as its sentence and icon go. */
export type NotificationKind =
  | 'team_assigned'
  | 'assigned'
  | 'mentioned'
  | 'keyword'
  | 'commented'
  | 'status_changed'
  | 'reassigned'
  | 'due_changed'
  | 'due_soon'
  | 'stage_changed'
  | 'requested'
  | 'approved'
  | 'rejected'
  | 'overdue'
  | 'payment_received'
  | 'imported'
  | 'captured'
  | 'received'
  | 'voids_flagged'
  | 'short_close_flagged'
  | 'edit_flagged'
  | 'other';

export const KINDS: readonly NotificationKind[] = [
  'team_assigned',
  'assigned',
  'mentioned',
  'keyword',
  'commented',
  'status_changed',
  'reassigned',
  'due_changed',
  'due_soon',
  'stage_changed',
  'requested',
  'approved',
  'rejected',
  'overdue',
  'payment_received',
  'imported',
  'captured',
  'received',
  'voids_flagged',
  'short_close_flagged',
  'edit_flagged',
];

/** The kind from the event type's last segment, e.g. flow.task.assigned. */
export function kindOf(notification: Pick<Notification, 'eventType'>): NotificationKind {
  if (notification.eventType === 'crm.deal.team_stage_changed') return 'stage_changed';
  const last = notification.eventType.split('.').pop() ?? '';
  return (KINDS as readonly string[]).includes(last) ? (last as NotificationKind) : 'other';
}

/** Waiting for the reader: it asked for action and nobody has handled it. */
export function needsYou(notification: Pick<Notification, 'needsAction' | 'done'>): boolean {
  return notification.needsAction && !notification.done;
}

/**
 * How many wait for the reader, from a needs-you list. The server counts every
 * page; a reply without a count leaves the rows that are loaded.
 */
export function waitingCount(
  pages: { notifications: Notification[]; needsYouCount?: number }[] | undefined
): number {
  return (
    pages?.[0]?.needsYouCount ??
    pages?.reduce((sum, page) => sum + page.notifications.filter(needsYou).length, 0) ??
    0
  );
}

/** An update row: the newest notification about a record, plus the rest. */
export type UpdateRow = {
  notification: Notification;
  /** Older updates about the same record folded into this row. */
  folded: Notification[];
  unread: boolean;
};

export type NotificationSections = {
  needsYou: Notification[];
  updates: UpdateRow[];
};

function subjectKey(n: Notification): string | null {
  return n.subjectType && n.subjectId ? `${n.app}:${n.subjectType}:${n.subjectId}` : null;
}

/**
 * Splits a newest-first list into what is waiting for the reader and the rest.
 * Updates about the same record fold into its newest row so a busy task reads
 * as one line, not a column of them.
 */
export function buildSections(notifications: Notification[]): NotificationSections {
  const waiting: Notification[] = [];
  const updates: UpdateRow[] = [];
  const bySubject = new Map<string, UpdateRow>();
  for (const n of notifications) {
    if (needsYou(n)) {
      waiting.push(n);
      continue;
    }
    const key = subjectKey(n);
    const existing = key ? bySubject.get(key) : undefined;
    if (existing) {
      existing.folded.push(n);
      existing.unread = existing.unread || !n.read;
      continue;
    }
    const row: UpdateRow = { notification: n, folded: [], unread: !n.read };
    updates.push(row);
    if (key) bySubject.set(key, row);
  }
  return { needsYou: waiting, updates };
}

/** Initials for an avatar, from up to two words of a name. */
export function initialsOf(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return '';
  const letters = words.length === 1 ? [words[0][0]] : [words[0][0], words[words.length - 1][0]];
  return letters.join('').toUpperCase();
}

const AVATAR_TONES = ['#fde4e2', '#dce8fb', '#e2f3e8', '#f6ecd8', '#ece4fb', '#dff2f4'];

/** A soft, stable background for a person's initials. */
export function avatarTone(seed: string): string {
  let hash = 0;
  for (const char of seed) hash = (hash * 31 + char.charCodeAt(0)) | 0;
  return AVATAR_TONES[Math.abs(hash) % AVATAR_TONES.length];
}
