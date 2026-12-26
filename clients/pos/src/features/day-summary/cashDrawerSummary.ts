import type { DaySummaryResponse } from '@voxire/voxie/pos/day_summary/v1/types';
import type { DaySummary, MovementTotal } from '../../shared/types/pos';
import type { CashMovement } from '../../shared/stores/cashDrawerStore';
import { roundCents } from '../../shared/utils/orderCalc';
import type { SessionCashFigures } from '../close-session/sessionCash';

interface BuildLocalDaySummaryParams {
  date: string;
  openingFloat: number;
  movements: CashMovement[];
  /** The drawer's currency the till last knew. */
  currency?: string | null;
}

interface DaySummaryFallbacks {
  date: string;
  openingFloat: number;
  movements?: CashMovement[];
  /** The open session's own cash from the server; null when unavailable. */
  sessionCash?: SessionCashFigures | null;
  /** The drawer's currency the till last knew, for when the server cannot be read. */
  currency?: string | null;
}

interface DateMovementTotals {
  sales: number;
  saleCount: number;
  refunds: number;
  cashDrops: number;
  paidIn: number;
  paidOut: number;
  swapsIn: number;
  swapsOut: number;
}

// The register's calendar day, not the UTC one: late in a Beirut evening the
// UTC date is already tomorrow, or still yesterday just after midnight.
export function localDate(now: Date = new Date()): string {
  const month = String(now.getMonth() + 1).padStart(2, '0');
  const day = String(now.getDate()).padStart(2, '0');
  return `${now.getFullYear()}-${month}-${day}`;
}

export function filterMovementsForDate(movements: CashMovement[], date: string): CashMovement[] {
  return movements.filter((movement) => {
    if (typeof movement.at !== 'string') return false;
    const at = new Date(movement.at);
    return !Number.isNaN(at.getTime()) && localDate(at) === date;
  });
}

// The caller has already checked drawer ownership and filtered accepted undos.
// Only use this device's dated entries when the server cannot be reached.
function localRegisterTotals({ movements, date, currency }: DaySummaryFallbacks) {
  if (!currency || !movements) return {};
  const groups = new Map<string, Omit<MovementTotal, 'amount'> & { units: number }>();
  for (const row of filterMovementsForDate(movements, date)) {
    if (['sale', 'change', 'refund', 'float'].includes(row.type)) continue;
    const entry = row.entry;
    const kind = entry?.kind === 'paid_out' || (!entry && row.type === 'paid_out')
      ? 'cash_out' : entry?.kind ?? (row.type === 'paid_in' ? 'cash_in' : row.type);
    const code = (row.currency || entry?.currency || currency).trim().toUpperCase();
    const paymentMethod = entry?.method || 'cash';
    const key = `${code}:${kind}:${paymentMethod}`;
    const units = Math.round(row.amount * 1000) + (groups.get(key)?.units ?? 0);
    if (!Number.isSafeInteger(units)) return {};
    groups.set(key, { kind, currency: code, paymentMethod, units });
  }
  const movementTotals = [...groups.values()].map(({ units, ...row }) => ({
    ...row, amount: (units / 1000).toFixed(3),
  }));
  return movementTotals.length ? { movementTotals } : {};
}

function summarizeDateMovements(movements: CashMovement[], date: string): DateMovementTotals {
  let sales = 0;
  let saleCount = 0;
  let refunds = 0;
  let cashDrops = 0;
  let paidIn = 0;
  let paidOut = 0;
  let swapsIn = 0;
  let swapsOut = 0;

  for (const movement of filterMovementsForDate(movements, date)) {
    // Cash in another currency is kept apart from the drawer's own, as the
    // drawer counts it.
    if (movement.currency) continue;
    switch (movement.type) {
      case 'sale':
        sales += movement.amount;
        saleCount += 1;
        break;
      case 'change':
        // Change given back from a sale paid in another currency: the cash
        // the sales left in the drawer is less by it.
        sales -= movement.amount;
        break;
      case 'refund':
        refunds += movement.amount;
        break;
      case 'drop':
        cashDrops += movement.amount;
        break;
      case 'paid_in':
        paidIn += movement.amount;
        break;
      case 'paid_out':
        paidOut += movement.amount;
        break;
      case 'swap_in':
        swapsIn += movement.amount;
        break;
      case 'swap_out':
        swapsOut += movement.amount;
        break;
      default:
        break;
    }
  }

  return {
    sales: roundCents(sales),
    saleCount,
    refunds: roundCents(refunds),
    cashDrops: roundCents(cashDrops),
    paidIn: roundCents(paidIn),
    paidOut: roundCents(paidOut),
    swapsIn: roundCents(swapsIn),
    swapsOut: roundCents(swapsOut),
  };
}

type DrawerFields = 'openingFloat' | 'closingCash' | 'cashDrops' | 'expectedCashSource';
export type VisibleDaySummary = Omit<DaySummary, DrawerFields> & Partial<Pick<DaySummary, DrawerFields>>;

export function businessSummary(response: DaySummaryResponse, date: string) {
  const totalSales = response.totalSales ?? 0;
  const totalRefunds = response.totalRefunds ?? 0;
  const totalOrders = response.totalOrders ?? 0;
  // Business-wide: every register's cash sales for the day. It is shown on
  // its own and never added to this drawer's expected cash.
  const cashSalesAllRegisters = response.paymentBreakdown?.cash ?? 0;
  return {
    date,
    grossSales: totalSales,
    netSales: roundCents(totalSales - totalRefunds),
    taxCollected: response.totalTax ?? 0,
    tips: response.totalTips ?? 0,
    refunds: totalRefunds,
    voids: 0,
    orderCount: totalOrders,
    averageTicket: totalOrders > 0 ? totalSales / totalOrders : 0,
    cashSalesAllRegisters,
  };
}

export function normalizeDaySummaryResponse(
  response: DaySummaryResponse,
  fallbacks: DaySummaryFallbacks,
): DaySummary {
  const dayMovements = summarizeDateMovements(fallbacks.movements ?? [], fallbacks.date);
  const session = fallbacks.sessionCash ?? null;

  const currency = session?.currency ?? fallbacks.currency ?? undefined;
  return {
    ...businessSummary(response, fallbacks.date),
    ...(session ? { movementTotals: session.movementTotals } : localRegisterTotals(fallbacks)),
    ...(currency ? { currency } : {}),
    cashDrops: session ? session.drops : dayMovements.cashDrops,
    openingFloat: session ? session.openingFloat : fallbacks.openingFloat,
    closingCash: session
      ? session.expectedCash
      : localExpectedCash(fallbacks.openingFloat, dayMovements),
    expectedCashSource: session ? 'server' : 'device',
  };
}

// This device's own drawer: its cash sales and refunds, never other registers'.
function localExpectedCash(openingFloat: number, movements: DateMovementTotals): number {
  return roundCents(
    openingFloat +
      movements.sales +
      movements.paidIn +
      movements.swapsIn -
      movements.cashDrops -
      movements.paidOut -
      movements.swapsOut -
      movements.refunds,
  );
}

export function buildLocalDaySummary({
  date,
  openingFloat,
  movements,
  currency,
}: BuildLocalDaySummaryParams): DaySummary {
  const dayMovements = summarizeDateMovements(movements, date);

  return {
    ...localRegisterTotals({ date, movements, currency, openingFloat }),
    date,
    ...(currency ? { currency } : {}),
    grossSales: dayMovements.sales,
    netSales: roundCents(dayMovements.sales - dayMovements.refunds),
    taxCollected: 0,
    tips: 0,
    refunds: dayMovements.refunds,
    voids: 0,
    orderCount: dayMovements.saleCount,
    averageTicket: dayMovements.saleCount > 0 ? dayMovements.sales / dayMovements.saleCount : 0,
    cashDrops: dayMovements.cashDrops,
    openingFloat,
    closingCash: localExpectedCash(openingFloat, dayMovements),
    expectedCashSource: 'device',
    cashSalesAllRegisters: dayMovements.sales,
  };
}
