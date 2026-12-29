import { createOneKitClient } from '@voxire/api';
import { StockServiceClient } from '@voxire/voxie/pos/stock/v1/client';
import { operatorTokenHeader } from '../../shared/services/api/operatorToken';
import { submitStockAction, type BuiltStockAction, type StockActionSubmission } from './inventoryWorkflow';

const stockClient = createOneKitClient(StockServiceClient, 'pos');

export const listBranchInventory = (branchId: string) =>
  stockClient.listInventory({ branchId });

export const listLowStock = (branchId: string) => stockClient.lowStock({ branchId });

/**
 * Sends one stock action to the service that owns it.
 *
 * The transfer route requires an `Idempotency-Key` (the server answers 428
 * without it), so it is attached here, from the key `submitStockAction` minted
 * once for the operator action. It travels in `RequestOptions`, which the
 * generated client already forwards, so no contract change is needed.
 *
 * Waste sends the key in the body as its `client_key`, which the server keeps
 * so the entry moves stock once, and the PIN employee's token, so the entry is
 * recorded under that employee.
 *
 * Takes a submission rather than a built action, so a retry of one action
 * re-sends the key that action already carries instead of minting a second one.
 */
export function sendStockAction({ action, payload, idempotencyKey }: StockActionSubmission) {
  switch (action) {
    case 'receive':
      return stockClient.receiveStock(payload, { headers: operatorTokenHeader() });
    case 'adjust':
      return stockClient.adjustStock(payload, { headers: operatorTokenHeader() });
    case 'waste':
      return stockClient.wasteStock(
        { ...payload, clientKey: idempotencyKey },
        { headers: operatorTokenHeader() },
      );
    case 'transfer':
      return stockClient.transferStock(payload, {
        headers: { ...operatorTokenHeader(), 'Idempotency-Key': idempotencyKey },
      });
  }
}

/** Sends one operator action under `key`, or under a key minted for it. */
export function recordStockAction(built: BuiltStockAction, key?: string): Promise<unknown> {
  return submitStockAction(built, sendStockAction, key);
}
