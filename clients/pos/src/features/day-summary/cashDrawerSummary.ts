import type { DaySummaryResponse } from '@voxire/voxie/pos/day_summary/v1/types';
import type { DaySummary } from '../../shared/types/pos';
import type { CashMovement } from '../../shared/stores/cashDrawerStore';
import { roundCents } from '../../shared/utils/orderCalc';
import type { SessionCashFigures } from '../close-session/sessionCash';

interface BuildLocalDaySummaryParams {
  date: string;
  openingFloat: number;
  movements: CashMovement[];
}

interface DaySummaryFallbacks {
  date: string;
  openingFloat: number;
  movements?: CashMovement[];
  /** The open session's own cash from the server; null when unavailable. */
  sessionCash?: SessionCashFigures | null;
}

interface DateMovementTotals {
  sales: number;
  saleCount: number;
  refunds: number;
  cashDrops: number;
  paidIn: number;
  paidOut: number;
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

function summarizeDateMovements(movements: CashMovement[], date: string): DateMovementTotals {
  let sales = 0;
  let saleCount = 0;
  let refunds = 0;
  let cashDrops = 0;
  let paidIn = 0;
  let paidOut = 0;

  for (const movement of filterMovementsForDate(movements, date)) {
    switch (movement.type) {
      case 'sale':
        sales += movement.amount;
        saleCount += 1;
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
  };
}

export function normalizeDaySummaryResponse(
  response: DaySummaryResponse,
  fallbacks: DaySummaryFallbacks,
): DaySummary {
  const totalSales = response.totalSales ?? 0;
  const totalRefunds = response.totalRefunds ?? 0;
  const totalOrders = response.totalOrders ?? 0;
  // Business-wide: every register's cash sales for the day. It is shown on
  // its own and never added to this drawer's expected cash.
  const cashSalesAllRegisters = response.paymentBreakdown?.cash ?? 0;
  const dayMovements = summarizeDateMovements(fallbacks.movements ?? [], fallbacks.date);
  const session = fallbacks.sessionCash ?? null;

  return {
    date: fallbacks.date,
    grossSales: totalSales,
    netSales: roundCents(totalSales - totalRefunds),
    taxCollected: response.totalTax ?? 0,
    tips: response.totalTips ?? 0,
    refunds: totalRefunds,
    voids: 0,
    orderCount: totalOrders,
    averageTicket: totalOrders > 0 ? totalSales / totalOrders : 0,
    cashDrops: session ? session.drops : dayMovements.cashDrops,
    openingFloat: session ? session.openingFloat : fallbacks.openingFloat,
    closingCash: session
      ? session.expectedCash
      : localExpectedCash(fallbacks.openingFloat, dayMovements),
    expectedCashSource: session ? 'server' : 'device',
    cashSalesAllRegisters,
  };
}

// This device's own drawer: its cash sales and refunds, never other registers'.
function localExpectedCash(openingFloat: number, movements: DateMovementTotals): number {
  return roundCents(
    openingFloat +
      movements.sales +
      movements.paidIn -
      movements.cashDrops -
      movements.paidOut -
      movements.refunds,
  );
}

export function buildLocalDaySummary({
  date,
  openingFloat,
  movements,
}: BuildLocalDaySummaryParams): DaySummary {
  const dayMovements = summarizeDateMovements(movements, date);

  return {
    date,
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
