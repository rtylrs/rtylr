import type { AlarmState } from '../../../../shared/alarm/alarm';
import { isOpenStatus } from './ticketPoller';

export interface AlarmTicket {
  status?: string | undefined;
  readyAt?: string | undefined;
  remindedAt?: string | undefined;
  acknowledgedAt?: string | undefined;
  /** Moves on every order step that rings; walk-in tickets never have one. */
  alertAt?: string | undefined;
}

/**
 * The alert a ticket is showing, acknowledged or not: ready (and every "call
 * again"), or an order step (accepted, preparing, a new estimate, cancelled).
 * Null while there is nothing to ring for.
 */
export function ticketAlertKey(ticket: AlarmTicket | null): string | null {
  if (!ticket) return null;
  if (ticket.status === 'ready') return `${ticket.readyAt ?? ''}|${ticket.remindedAt ?? ''}`;
  if ((ticket.status === 'waiting' || ticket.status === 'cancelled') && ticket.alertAt) {
    return `${ticket.status}|${ticket.alertAt}`;
  }
  return null;
}

/**
 * The key changes on every new alert, so each one rings once. An acknowledged
 * ticket is silent until the next alert, which clears the acknowledgement on
 * the server and moves the key. `heardKey` is an alert this phone answered
 * that the server cannot record (a cancelled order).
 */
export function ticketRingKey(
  ticket: AlarmTicket | null,
  heardKey: string | null = null
): string | null {
  if (!ticket || ticket.acknowledgedAt) return null;
  const key = ticketAlertKey(ticket);
  return key !== null && key === heardKey ? null : key;
}

/**
 * Only a ready order rings until the customer answers; every other step
 * (accepted, preparing, a new estimate, cancelled) rings once, like a
 * notification.
 */
export function ringsUntilAnswered(ticket: AlarmTicket | null): boolean {
  return ticket?.status === 'ready';
}

export function ticketAlarmState(
  ticket: AlarmTicket | null,
  title?: string,
  bellSrc?: string,
  heardKey: string | null = null
): AlarmState {
  return {
    keepAwake: isOpenStatus(ticket?.status),
    ringKey: ticketRingKey(ticket, heardKey),
    once: !ringsUntilAnswered(ticket),
    title,
    bellSrc,
  };
}

export interface RingingTicket {
  token: string;
  ticket: AlarmTicket | null;
  heardKey?: string | null;
  /** Flashed in the tab title while this ticket rings. */
  title?: string;
}

/**
 * One alarm for several tickets on one page. Any new alert changes the key and
 * rings; answering one ticket changes it too, so the others keep ringing.
 */
export function ticketsAlarmState(tickets: RingingTicket[], bellSrc?: string): AlarmState {
  const ringing = tickets
    .map((entry) => ({ entry, key: ticketRingKey(entry.ticket, entry.heardKey ?? null) }))
    .filter((item): item is { entry: RingingTicket; key: string } => item.key !== null);
  return {
    keepAwake: tickets.some((entry) => isOpenStatus(entry.ticket?.status)),
    ringKey: ringing.length
      ? ringing.map(({ entry, key }) => `${entry.token}:${key}`).join(' ')
      : null,
    once: !ringing.some(({ entry }) => ringsUntilAnswered(entry.ticket)),
    title: ringing[0]?.entry.title,
    bellSrc,
  };
}

const HEARD_STORAGE_KEY = 'pager:heard';
const MAX_HEARD = 20;

function readHeard(): Record<string, string> {
  try {
    const parsed: unknown = JSON.parse(window.localStorage.getItem(HEARD_STORAGE_KEY) ?? '{}');
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, string>) : {};
  } catch {
    return {};
  }
}

/** The alert this phone last answered for an order ticket, kept across reloads. */
export function heardAlert(token: string): string | null {
  const key = readHeard()[token];
  return typeof key === 'string' ? key : null;
}

export function rememberHeardAlert(token: string, key: string): void {
  try {
    const rest = Object.entries(readHeard()).filter(([stored]) => stored !== token);
    const next = Object.fromEntries([...rest.slice(-(MAX_HEARD - 1)), [token, key]]);
    window.localStorage.setItem(HEARD_STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Private mode: the answer lasts until the page reloads.
  }
}
