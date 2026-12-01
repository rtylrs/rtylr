import type { Ticket } from '@voxire/voxie/pager/v1/types';

/**
 * The page polls every few seconds and the server records it at most every
 * 20 seconds, so a phone seen within this window still has the page open.
 */
export const PAGE_OPEN_WINDOW_MS = 45_000;

/**
 * A ready order nobody has answered for this long has rung (and been pushed)
 * at least twice: the staff should call the order out loud.
 */
export const UNANSWERED_AFTER_MS = 60_000;

/** How the customer's phone will hear about the order. */
export type PhoneReach = 'page' | 'push' | 'none';

function since(at: string | undefined, serverTime: string | undefined): number {
  return Date.parse(serverTime ?? '') - Date.parse(at ?? '');
}

export function phoneReach(ticket: Ticket, serverTime: string | undefined): PhoneReach {
  const seenAgo = since(ticket.phoneSeenAt, serverTime);
  if (!Number.isNaN(seenAgo) && seenAgo <= PAGE_OPEN_WINDOW_MS) return 'page';
  if (ticket.pushOn) return 'push';
  return 'none';
}

/** True for a ready order whose last ring has gone unanswered too long. */
export function notAnswering(ticket: Ticket, serverTime: string | undefined): boolean {
  if (ticket.status !== 'ready' || ticket.acknowledgedAt) return false;
  const ringAgo = since(ticket.remindedAt || ticket.readyAt, serverTime);
  return !Number.isNaN(ringAgo) && ringAgo >= UNANSWERED_AFTER_MS;
}
