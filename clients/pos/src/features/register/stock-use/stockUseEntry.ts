import type { ReasonChoice, ReasonKind } from '../../../shared/services/reasons/reasonChoice';
import { choicePayload } from '../../../shared/services/reasons/reasonChoice';
import type { NewStockUse } from '../../../shared/stores/stockUseQueueStore';
import type { StockProduct, StockStaff } from '../../../shared/stores/stockPickStore';
import { TranslatableError } from '../../../shared/utils/translatableError';
import type { StockUseKind } from '../registerTypes';

/** The owner's reason list for each use. Stock used in service explains itself, so it has only a note. */
export const USE_REASONS: Record<StockUseKind, Extract<ReasonKind, 'waste' | 'staff_meal'> | null> = {
  waste: 'waste',
  staff_meal: 'staff_meal',
  used_in_service: null,
};

interface StockUseInput {
  kind: StockUseKind;
  businessId: string | null;
  locationId: number | null;
  operatorToken: string | null;
  employeeId?: string;
  cashierName?: string;
  product: StockProduct | null;
  quantityInput: string;
  choice: ReasonChoice;
  staff: StockStaff | null;
  orderId: string;
}

/** The server keeps thousandths of a unit. */
export function parseQuantity(input: string): number {
  const quantity = Math.round(Number(input) * 1000) / 1000;
  if (!Number.isFinite(quantity) || quantity <= 0) {
    throw new TranslatableError('Quantity must be greater than zero.', 'register.stock.errors.quantity');
  }
  return quantity;
}

/** One entry with its own key and the time it was made, ready to send now or later. */
export function buildStockUse(input: StockUseInput): NewStockUse {
  const { kind, businessId, locationId, product, staff } = input;
  if (!businessId || !locationId) {
    throw new TranslatableError(
      'Select a terminal and sign in before recording stock.',
      'register.stock.errors.notSignedIn'
    );
  }
  if (!product) {
    throw new TranslatableError('Choose a product.', 'register.stock.errors.product');
  }
  if (kind === 'staff_meal' && !staff) {
    throw new TranslatableError('Choose who had the meal.', 'register.stock.errors.staff');
  }
  const { reason, note } = choicePayload(input.choice);
  return {
    businessId,
    operatorToken: input.operatorToken,
    productName: product.name,
    unit: product.unit,
    ...(kind === 'staff_meal' && staff ? { staffName: staff.name } : {}),
    ...(input.employeeId ? { employeeId: input.employeeId } : {}),
    ...(input.cashierName ? { cashierName: input.cashierName } : {}),
    request: {
      branchId: String(locationId),
      productId: product.id,
      quantity: parseQuantity(input.quantityInput),
      useKind: kind,
      ...(reason ? { reason } : {}),
      ...(note ? { note } : {}),
      ...(kind === 'staff_meal' && staff ? { relatedUserId: staff.userId } : {}),
      ...(kind === 'used_in_service' && input.orderId ? { orderId: input.orderId } : {}),
      fromRegister: true,
      occurredAt: new Date().toISOString(),
      clientKey: crypto.randomUUID(),
    },
  };
}
