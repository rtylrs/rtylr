import type { Ticket } from '@voxire/voxie/pager/v1/types';

/** The open steps of an order on the board, in the order they happen. */
export const ORDER_STAGES = ['pending', 'confirmed', 'preparing', 'ready'] as const;
export type OrderStage = (typeof ORDER_STAGES)[number];

/** What the board can ask the POS to move an order to. */
export type OrderStep = 'confirmed' | 'preparing' | 'ready' | 'served' | 'cancelled';

export type OrderSource = 'menu' | 'counter';

/** The step a ticket's order is at; null for a walk-in phone. */
export function orderStage(ticket: Ticket): OrderStage | null {
  if (!ticket.orderId) return null;
  const known = ORDER_STAGES.find((stage) => stage === ticket.orderStatus);
  if (known) return known;
  return ticket.status === 'ready' ? 'ready' : 'confirmed';
}

export function orderSource(ticket: Ticket): OrderSource | null {
  return ticket.source === 'menu' || ticket.source === 'counter' ? ticket.source : null;
}

/** The step the main button on an order card moves it to. */
export const NEXT_STEP: Record<OrderStage, OrderStep> = {
  pending: 'confirmed',
  confirmed: 'preparing',
  preparing: 'ready',
  ready: 'served',
};

/** A ready order is handed over or not; anything before it can still be called off. */
export function canCancel(stage: OrderStage): boolean {
  return stage !== 'ready';
}

/**
 * A new estimate only counts once the order is taken on: accepting a pending
 * order estimates it again from then.
 */
export function canSetEta(stage: OrderStage | null): boolean {
  return stage !== 'pending' && stage !== 'ready';
}

/** Pending orders first, as they wait on the staff; otherwise the server's order. */
export function pendingFirst(tickets: Ticket[]): Ticket[] {
  const pending = tickets.filter((ticket) => orderStage(ticket) === 'pending');
  return pending.length === 0
    ? tickets
    : [...pending, ...tickets.filter((ticket) => orderStage(ticket) !== 'pending')];
}

/** Minutes left until a time, rounded up; null without one. */
export function minutesUntil(
  at: string | undefined,
  serverTime: string | undefined
): number | null {
  const left = Date.parse(at ?? '') - Date.parse(serverTime ?? '');
  return Number.isNaN(left) ? null : Math.max(0, Math.ceil(left / 60_000));
}

export const ETA_MIN_MINUTES = 1;
export const ETA_MAX_MINUTES = 120;
export const ETA_STEPS = [-5, 5, 15] as const;

/**
 * The minutes from now an ETA step asks for, kept within what the server
 * takes; null when the step would change nothing. Without an estimate the
 * order is treated as due now, so only adding time makes sense.
 */
export function shiftedEta(left: number | null, step: number): number | null {
  if (left === null && step < 0) return null;
  const from = left ?? 0;
  const next = Math.min(ETA_MAX_MINUTES, Math.max(ETA_MIN_MINUTES, from + step));
  return next === left ? null : next;
}

export const MENU_ORDER_TYPES = ['self_service', 'pickup', 'dine_in'] as const;
export type MenuOrderType = (typeof MENU_ORDER_TYPES)[number];

/** The comma separated list UpdateSettings takes after one box changes; "" is none. */
export function menuOrderTypesPatch(
  current: readonly string[] | undefined,
  type: MenuOrderType,
  on: boolean
): string {
  return MENU_ORDER_TYPES.filter((candidate) =>
    candidate === type ? on : (current ?? []).includes(candidate)
  ).join(',');
}

/** Kitchen capacity choices, orders per 15 minutes; 0 turns it off. */
const CAPACITY_OPTIONS = [0, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 25, 30, 40, 50] as const;

/** The choices, plus a saved value that is not one of them. */
export function capacityChoices(saved: number | undefined): number[] {
  return [...new Set<number>([...CAPACITY_OPTIONS, saved ?? 0])].sort((a, b) => a - b);
}

export const BUSY_EXTRA_OPTIONS = [10, 15, 20] as const;
export const BUSY_FOR_OPTIONS = [15, 30, 60] as const;
