import type { DaySummaryResponse } from '@voxire/voxie/pos/day_summary/v1/types';
import type { DaySummary } from '../../shared/types/pos';
import type { CashMovement } from '../../shared/stores/cashDrawerStore';
import { roundCents } from '../../shared/utils/orderCalc';

interface BuildLocalDaySummaryParams {
  date: string;
  openingFloat: number;
  movements: CashMovement[];
}

interface DaySummaryFallbacks {
  date: string;
  openingFloat: number;
  movements?: CashMovement[];
}

interface DateMovementTotals {
  sales: number;
  saleCount: number;
  refunds: number;
  cashDrops: number;
  paidIn: number;
  paidOut: number;
}

export function filterMovementsForDate(movements: CashMovement[], date: string): CashMovement[] {
  return movements.filter((movement) => typeof movement.at === 'string' && movement.at.slice(0, 10) === date);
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
  const cashSales = response.paymentBreakdown?.cash ?? 0;
  const dayMovements = summarizeDateMovements(fallbacks.movements ?? [], fallbacks.date);
  const expectedCash = roundCents(
    fallbacks.openingFloat +
      cashSales +
      dayMovements.paidIn -
      dayMovements.cashDrops -
      dayMovements.paidOut,
  );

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
    cashDrops: dayMovements.cashDrops,
    openingFloat: fallbacks.openingFloat,
    closingCash: expectedCash,
  };
}

export function buildLocalDaySummary({
  date,
  openingFloat,
  movements,
}: BuildLocalDaySummaryParams): DaySummary {
  const dayMovements = summarizeDateMovements(movements, date);
  const expectedCash = roundCents(
    openingFloat +
      dayMovements.sales +
      dayMovements.paidIn -
      dayMovements.cashDrops -
      dayMovements.paidOut -
      dayMovements.refunds,
  );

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
    closingCash: expectedCash,
  };
}
