import type { PushKind, PushText } from './pushAlerts';
import { ticketRingKey, type AlarmTicket } from './ticketAlarm';

/** What the customer sees of a POS order, in order. Keys under pager.order.steps. */
export const ORDER_STEPS = ['received', 'accepted', 'preparing', 'ready', 'collected'] as const;
export type OrderStep = (typeof ORDER_STEPS)[number];

const STEP_FOR_STATUS: Record<string, OrderStep> = {
  pending: 'received',
  confirmed: 'accepted',
  preparing: 'preparing',
  ready: 'ready',
  collected: 'collected',
};

export interface OrderTicket extends AlarmTicket {
  orderStatus?: string | undefined;
  expectedReadyAt?: string | undefined;
  serverTime?: string | undefined;
}

export function isCancelledOrder(ticket: OrderTicket): boolean {
  return ticket.status === 'cancelled' || ticket.orderStatus === 'cancelled';
}

/** The step to show, or null for a walk-in ticket that follows no order. */
export function orderStep(ticket: OrderTicket): OrderStep | null {
  if (ticket.status === 'collected') return 'collected';
  if (ticket.status === 'ready') return 'ready';
  return STEP_FOR_STATUS[ticket.orderStatus ?? ''] ?? null;
}

export type Eta = { from: number; to: number } | 'soon';

/**
 * The venue's estimate as a short range ("15–20 min"), by the server's clock so
 * a phone set to the wrong time still reads it right. Null without an estimate.
 */
export function etaRange(expectedReadyAt?: string, serverTime?: string): Eta | null {
  const left = Date.parse(expectedReadyAt ?? '') - Date.parse(serverTime ?? '');
  if (Number.isNaN(left)) return null;
  const minutes = Math.ceil(left / 60_000);
  if (minutes <= 0) return 'soon';
  const floor = Math.floor(minutes / 5) * 5;
  return { from: Math.max(1, floor), to: floor + 5 };
}

/** Which push text names the alert the ticket is ringing for, null when silent. */
export function alertKind(
  ticket: OrderTicket | null,
  heardKey: string | null = null
): PushKind | null {
  if (!ticket || ticketRingKey(ticket, heardKey) === null) return null;
  if (ticket.status === 'ready') return ticket.remindedAt ? 'remind' : 'ready';
  if (ticket.status === 'cancelled') return 'cancelled';
  return ticket.orderStatus === 'preparing' ? 'preparing' : 'confirmed';
}

type Translate = (key: string, options?: Record<string, unknown>) => string;

/** The lock-screen text for every kind of push, in the visitor's language. */
export function pushTextFor(
  t: Translate,
  { label, labelKind, venue }: { label: string; labelKind?: string; venue: string }
): PushText {
  const named = labelKind === 'name';
  const message = (kind: PushKind, nameVariant = false) => ({
    title: t(`pager.push.${kind}Title${nameVariant && named ? 'Name' : ''}`, { label }),
    body: t(`pager.push.${kind}Body`, { venue }),
  });
  return {
    ready: message('ready', true),
    remind: message('remind', true),
    confirmed: message('confirmed'),
    preparing: message('preparing'),
    cancelled: message('cancelled'),
    eta: message('eta'),
  };
}
