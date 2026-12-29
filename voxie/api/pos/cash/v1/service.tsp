import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.cash.v1;

/** CashService defines POS cash drawer movement endpoints. */
@route("/pos/cash/v1")
interface CashService {
  /** Returns cash movements for a given session. */
  @get
  @route("/movements")
  listCashMovements(...ListCashMovementsRequest): ListCashMovementsResponse;

  /** Lists the cash in a location's safe per currency. */
  @get
  @route("/safe-balances")
  listSafeBalances(...ListSafeBalancesRequest): ListSafeBalancesResponse;

  /** Records a Register entry. Retrying with the same client_entry_id never records it twice. */
  @post
  @route("/entries")
  createRegisterEntry(...CreateRegisterEntryRequest): CreateRegisterEntryResponse;

  /** Records a currency swap inside the drawer as two linked entries. Retrying with the same swap_key never records it twice. */
  @post
  @route("/swaps")
  createCurrencySwap(...CreateCurrencySwapRequest): CreateCurrencySwapResponse;

  /** Attaches the receipt photo to a Register entry that has none, such as one made offline. A photo already attached is never replaced. */
  @post
  @route("/entries/receipt")
  attachRegisterReceipt(...AttachRegisterReceiptRequest): AttachRegisterReceiptResponse;

  /** Undoes the caller's own Register entry while its register is still open. The entry stays in History. Refused with a 409 once the register has closed, and for entries only a manager may correct. */
  @post
  @route("/entries/void")
  voidRegisterEntry(...VoidRegisterEntryRequest): VoidRegisterEntryResponse;

  /** Checks whether the current manager may review an unresolved cash posting at this till. */
  @post
  @route("/legacy-links/review")
  reviewLegacyCashLink(...ReviewLegacyCashLinkRequest): ReviewLegacyCashLinkResponse;

  /** Links a failed legacy queue item to a verified posting without changing cash. */
  @post
  @route("/legacy-links")
  linkLegacyCashMovement(...LinkLegacyCashMovementRequest): LinkLegacyCashMovementResponse;

  /** Confirms an exact previously committed cash link after a lost reply. Never creates a link. */
  @post
  @route("/legacy-links/confirm")
  confirmLegacyCashLink(...LinkLegacyCashMovementRequest): LinkLegacyCashMovementResponse;

  /** Records a cash drop. */
  @post
  @route("/drop")
  cashDrop(...CashDropRequest): CashDropResponse;

  /** Records a cash pickup. */
  @post
  @route("/pickup")
  cashPickup(...CashPickupRequest): CashPickupResponse;

  /** Records a cash drawer adjustment. Send the PIN token from verify-pin of a manager who may approve cash at the location in the X-POS-Operator-Token header; the adjustment is recorded and approved under that person. Refused without it. */
  @post
  @route("/adjust")
  cashAdjust(...CashAdjustRequest): CashAdjustResponse;
}
