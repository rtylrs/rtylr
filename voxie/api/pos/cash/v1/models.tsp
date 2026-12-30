import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.cash.v1;

/** CashMovement is a recorded cash drawer movement. */
model CashMovement {
  @encode(string)
  id: int64;

  @encode(string)
  business_id: int64;

  @encode(string)
  branch_id: int64;

  @encode(string)
  terminal_id?: int64;

  @encode(string)
  session_id: int64;

  @encode(string)
  employee_id: int64;

  /** recorded_by_user_id is the account the device was signed in with. */
  @encode(string)
  recorded_by_user_id?: int64;

  /** pos_user_id is the POS staff record of the employee who signed in with their PIN. */
  @encode(string)
  pos_user_id?: int64;

  client_entry_id?: string;

  /** swap_key links the two legs of a currency swap (types swap_out and swap_in); absent on every other entry. */
  swap_key?: string;

  /** void_of_id is the entry this one undoes, on type void only. The entry it undoes keeps its row, with review_status voided when the cashier undid it and rejected when a manager rejected it. */
  @encode(string)
  void_of_id?: int64;

  type: string;

  /** customer_id is the customer who paid or left the money, on customer_payment and customer_deposit entries; absent on every other entry. */
  @encode(string)
  customer_id?: int64;

  /** amount is in currency, exact to its minor_units decimals. */
  amount: float64;

  currency: string;

  /** minor_units is how many decimals amounts in currency carry: 2 for USD and LBP, 3 for KWD, BHD, OMR and JOD, 0 for JPY. */
  @minValue(0)
  @maxValue(3)
  minor_units: int32;

  /** exchange_rate is the rate the entry was recorded at: how much of currency one unit of the base currency buys (1 USD = 89500 LBP), as a decimal string. An entry made offline keeps the till's rate. Absent when no rate was known. */
  exchange_rate?: string;

  /** server_exchange_rate is the business's rate in use when the entry reached the server, present when the till sent its own rate. */
  server_exchange_rate?: string;

  /** rate_flag says why a manager should look at the rate: "gap" when exchange_rate differs from server_exchange_rate by more than the business's threshold, "no_server_rate" when the server had no rate to compare. Absent when the rate needs no look. The entry is recorded either way. */
  rate_flag?: string;

  /** base_amount is amount / exchange_rate, rounded to base_minor_units decimals. Absent when no rate was known. */
  base_amount?: float64;

  base_currency: string;

  @minValue(0)
  @maxValue(3)
  base_minor_units: int32;

  payment_method: string;

  /** category_id is the Finance expense category of an expense; absent when it has none and on every other type. */
  @encode(string)
  category_id?: int64;

  /** supplier_id is the supplier an expense paid or a delivery on account came from; absent when it names none. A supplier typed at the till comes back here with the id it was given. */
  @encode(string)
  supplier_id?: int64;

  /** supplier_name is the current name of supplier_id. */
  supplier_name?: string;

  /** purchase_order_id is the business's purchase order the goods of this entry were checked against; absent when none was picked. Filled on the entry a create returns. */
  @encode(string)
  purchase_order_id?: int64;

  /** items are the goods that arrived with this entry, as recorded. Filled on the entry a create returns. */
  items?: RegisterEntryItem[];

  /** bill_id is the Finance bill a delivery on account opened for its supplier; absent on every other entry. */
  @encode(string)
  bill_id?: int64;

  /** from_place is where the cash came from: drawer, safe, outside, or exchange for the money a currency swap brought in, or payable for a delivery on account, which the business owes its supplier. Empty for an entry recorded before places. A customer payment or deposit by card, Whish or OMT never touches the drawer, so it goes from outside to outside. */
  from_place?: string;

  /** from_place_id is the session id for a drawer and the location id for a safe; absent for outside. */
  @encode(string)
  from_place_id?: int64;

  /** to_place is where the cash went: drawer, safe, outside, or exchange for the money a currency swap gave out. Empty for an entry recorded before places. */
  to_place?: string;

  /** to_place_id is the session id for a drawer and the location id for a safe; absent for outside. */
  @encode(string)
  to_place_id?: int64;

  reference_number?: string;
  receipt_name?: string;

  /** attachment_url is the receipt photo: the link the CDN upload returned. Empty when there is none. */
  attachment_url?: string;

  description?: string;
  reason?: string;

  /** note is what the cashier added to the reason. */
  note?: string;

  review_status: string;

  @encode(string)
  approved_by?: int64;

  /** occurred_at is when the entry happened at the till, which is earlier than created_at for an entry made offline. */
  occurred_at?: string;

  /** created_at is when the record was created. */
  created_at: string;
}

model CreateRegisterEntryRequest {
  /** client_entry_id is generated by the POS once per entry; a retry with the same id returns the entry already recorded. */
  @Onkt.required
  @minLength(8)
  @maxLength(64)
  client_entry_id?: string;

  /** type is drop, cash_in, cash_out, expense (it leaves the drawer like cash_out and also becomes a Finance expense; refused while the business does not have the Register), delivery_on_account (goods a supplier left on credit: no money moves, the drawer is left alone and an open Finance bill is created for the supplier once however often it is sent; it needs a supplier and client_entry_id, carries at most two decimals since bills are kept in cents, and is refused while the business does not have the Register), customer_payment (a customer paying what they owe: it pays their open invoices in this currency oldest due first, and anything left over becomes their store credit) or customer_deposit (money a customer leaves to spend later, kept as store credit). */
  @Onkt.required
  type?: string;

  /** customer_id is required on customer_payment and customer_deposit and refused on every other type. It must be a customer of the business. */
  @minValueExclusive(0)
  @encode(string)
  customer_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  branch_id?: int64;

  @encode(string)
  terminal_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  session_id?: int64;

  /** amount is in currency and may carry no more decimals than it takes: 2 for USD and LBP, 3 for KWD. */
  @Onkt.required
  @minValueExclusive(0)
  amount?: float64;

  /** currency is any currency the business accepts (its base, the ones it added, or the location's own); it defaults to the location's currency. */
  @maxLength(10)
  currency?: string;

  /** exchange_rate is the rate the till used: how much of currency one unit of the base currency buys (1 USD = 89500 LBP), as a decimal string. An entry made offline sends the rate the till had then, and it is kept; a big gap from the server's rate marks the entry for review but never refuses it. Omitted, the server's rate in use is recorded. */
  @maxLength(32)
  exchange_rate?: string;

  /** payment_method defaults to cash. customer_payment and customer_deposit also take card, whish or omt, which leave the drawer alone. delivery_on_account is on_account, its default; every other type is cash only. A customer_payment must carry at most two decimals, since invoices are kept in cents. */
  @maxLength(16)
  payment_method?: string;

  /** category_id files an expense or a delivery on account under one of the business's Finance expense categories. Omitted, the entry has none. Only those two types take it. */
  @encode(string)
  category_id?: int64;

  /** supplier_id is the business's supplier an expense paid or a delivery on account came from, as the till last knew it. Only those two types take a supplier, and a delivery on account needs supplier_id or supplier_name. An id that is not this business's supplier is ignored and supplier_name is used instead, so an entry made offline is never refused for it. */
  @encode(string)
  supplier_id?: int64;

  /** supplier_name is the supplier's name as the cashier picked or typed it; send it with supplier_id. Without a usable supplier_id the server uses the business's active supplier of that name (letter case ignored), or adds one for a manager to complete later, once however often the entry is sent. */
  @maxLength(255)
  supplier_name?: string;

  /** purchase_order_id is an open purchase order of the business whose goods arrived, picked at the till. An expense or a delivery on account with it needs items. A purchase order that is received in full, cancelled, going to another location than branch_id or of another supplier does not refuse the entry, which may have been made offline: its items are kept as plain goods and History flags it. */
  @encode(string)
  purchase_order_id?: int64;

  /** items are the goods that arrived, which add stock at the till's location once however often the entry is sent, so an entry with items needs client_entry_id. Only an expense or a delivery on account takes items. Each product must be the business's own, and one product's lines together may not pass 1000000. A product deleted since, or whose stock total cannot hold more, keeps its line without stock and History flags it. */
  @maxItems(100)
  items?: RegisterEntryItem[];

  /** due_date is when the bill of a delivery on account falls due, as YYYY-MM-DD. Omitted, it follows the supplier's payment terms ("Net 30", "30 days" or a number of days), else 30 days after the entry's day in the business's time zone. Only a delivery on account takes it. */
  @maxLength(10)
  due_date?: string;

  /** source is where cash in comes from: outside (the default) or safe. Drops and cash out always leave the drawer. */
  @maxLength(16)
  source?: string;

  @maxLength(100)
  reference_number?: string;

  @maxLength(255)
  receipt_name?: string;

  /** attachment_url is the receipt photo: exactly the link a CDN upload by this business returned. Made offline, the entry is sent without it and the photo is attached later. */
  @maxLength(1024)
  attachment_url?: string;

  @maxLength(2000)
  description?: string;

  /** reason is why the cash moved: a built-in code or the owner's own words from the business's cash reason list, or "other". Types that say why by themselves send none. It is never checked against the list, which may have changed since the cash moved. */
  @maxLength(2000)
  reason?: string;

  /** note is what the cashier added to the reason. The till asks for one with "other"; an entry without it is still recorded, since the cash has already moved. */
  @maxLength(1000)
  note?: string;

  /** occurred_at is when the entry was made on the device (RFC 3339); it defaults to now. */
  occurred_at?: string;

  /** operator_token is the token verify-pin returned to the employee who made the entry. With it, the entry is recorded under that employee and their own permission is checked. Sensitive: do not log this field. */
  @maxLength(4096)
  operator_token?: string;
}

/** RegisterEntryItem is one line of goods that arrived with a Register entry. */
model RegisterEntryItem {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  product_id?: int64;

  /** quantity is how much arrived, as a decimal string above zero with at most three decimals. */
  @Onkt.required
  @maxLength(24)
  quantity?: string;

  /** unit_cost is what one unit cost in the entry's currency, as a decimal string up to 1000000000 with at most three decimals. Stock keeps it in the business's currency at the entry's rate. Omitted, or without a rate, the purchase order line's cost is used, else the product's cost. */
  @maxLength(24)
  unit_cost?: string;

  /** purchase_order_item_id is the line of purchase_order_id this confirms; its product must be product_id. On a stored entry it is absent when the line was not counted against the order. */
  @encode(string)
  purchase_order_item_id?: int64;
}

model CreateRegisterEntryResponse {
  entry: CashMovement;

  /** duplicate is true when client_entry_id had already been recorded and nothing new was created. */
  duplicate: boolean;
}

/**
 * CreateCurrencySwapRequest changes one currency for another inside a
 * session's drawer: out_amount of out_currency leaves the drawer and
 * in_amount of in_currency comes in, each at its own rate.
 */
model CreateCurrencySwapRequest {
  /** swap_key is generated by the POS once per swap; a retry with the same key returns the swap already recorded. */
  @Onkt.required
  @minLength(8)
  @maxLength(64)
  swap_key?: string;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  branch_id?: int64;

  @encode(string)
  terminal_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  session_id?: int64;

  /** out_currency is the currency that leaves the drawer: one the business accepts. */
  @Onkt.required
  @maxLength(10)
  out_currency?: string;

  /** out_amount may carry no more decimals than out_currency takes. */
  @Onkt.required
  @minValueExclusive(0)
  out_amount?: float64;

  /** out_exchange_rate is the till's rate for out_currency (1 base = X), as a decimal string. Omitted, the server's rate in use is recorded. */
  @maxLength(32)
  out_exchange_rate?: string;

  /** in_currency is the currency that comes into the drawer: one the business accepts, never out_currency. */
  @Onkt.required
  @maxLength(10)
  in_currency?: string;

  /** in_amount may carry no more decimals than in_currency takes. */
  @Onkt.required
  @minValueExclusive(0)
  in_amount?: float64;

  /** in_exchange_rate is the till's rate for in_currency (1 base = X), as a decimal string. Omitted, the server's rate in use is recorded. */
  @maxLength(32)
  in_exchange_rate?: string;

  @maxLength(2000)
  reason?: string;

  /** occurred_at is when the swap was made on the device (RFC 3339); it defaults to now. */
  occurred_at?: string;

  /** operator_token is the token verify-pin returned to the employee who made the swap. Sensitive: do not log this field. */
  @maxLength(4096)
  operator_token?: string;
}

/** CurrencySwap is one swap: the leg that left the drawer and the leg that came in. A gap between a leg's rate and the server's is flagged on that leg. */
model CurrencySwap {
  swap_key: string;
  out_leg: CashMovement;
  in_leg: CashMovement;
}

model CreateCurrencySwapResponse {
  swap: CurrencySwap;

  /** duplicate is true when swap_key had already been recorded and nothing new was created. */
  duplicate: boolean;
}

model AttachRegisterReceiptRequest {
  /** id is the Register entry the photo is for. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  id?: int64;

  /** branch_id is the till's location; the entry must have been recorded there. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  branch_id?: int64;

  /** attachment_url is exactly the link a CDN upload by this business returned. */
  @Onkt.required
  @minLength(1)
  @maxLength(1024)
  attachment_url?: string;

  /** operator_token is the token verify-pin returned to the employee signed in now. Sensitive: do not log this field. */
  @maxLength(4096)
  operator_token?: string;
}

model AttachRegisterReceiptResponse {
  entry: CashMovement;
}

model VoidRegisterEntryRequest {
  /** void_key is generated by the POS once per undo; a retry with the same key returns the undo already recorded. */
  @Onkt.required
  @minLength(8)
  @maxLength(64)
  void_key?: string;

  /** client_entry_id is the POS's own id of the entry to undo. Send this or swap_key, never both. */
  @maxLength(64)
  client_entry_id?: string;

  /** swap_key is the POS's own key of the currency swap to undo; both of its legs are undone together. */
  @maxLength(64)
  swap_key?: string;

  /** branch_id is the till's location; the entry must have been recorded there. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  branch_id?: int64;

  /** session_id is the register session the entry was recorded in. It must still be open. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  session_id?: int64;

  /** reason is a built-in code or the owner's own words from the correction list. */
  @Onkt.required
  @minLength(1)
  @maxLength(255)
  reason?: string;

  /** note is what the cashier added to the reason. */
  @maxLength(1000)
  note?: string;

  /** occurred_at is when the cashier undid the entry, for an undo sent later from the offline queue. */
  occurred_at?: string;

  /** operator_token is the token verify-pin returned to the employee who undid the entry. Sensitive: do not log this field. */
  @Onkt.required
  @minLength(1)
  @maxLength(4096)
  operator_token?: string;
}

model VoidRegisterEntryResponse {
  /** entries are the rows that undo the entry: one, or one per leg of a currency swap. */
  entries: CashMovement[];

  /** duplicate is true when void_key had already been recorded and nothing new was created. */
  duplicate: boolean;
}

model CashAdjustRequest {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  branch_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  terminal_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  session_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  employee_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  amount?: float64;

  @Onkt.required
  reason: string;
}

model CashAdjustResponse {
  @encode(string)
  movement_id: int64;

  message: string;
}

model CashDropRequest {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  branch_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  terminal_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  session_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  employee_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  amount?: float64;

  @Onkt.required
  reason: string;
}

model CashDropResponse {
  @encode(string)
  movement_id: int64;

  message: string;
}

model CashPickupRequest {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  branch_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  terminal_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  session_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  employee_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  amount?: float64;

  @Onkt.required
  reason: string;
}

model CashPickupResponse {
  @encode(string)
  movement_id: int64;

  message: string;
}

model ListSafeBalancesRequest {
  @Onkt.required
  @minValueExclusive(0)
  @query("location_id")
  @encode(string)
  location_id?: int64;
}

/** The cash in one location's safe in one currency. */
model SafeBalance {
  currency: string;
  amount: float64;
}

model ListSafeBalancesResponse {
  balances: SafeBalance[];
}

model ListCashMovementsRequest {
  @Onkt.required
  @minValueExclusive(0)
  @query("session_id")
  @encode(string)
  session_id?: int64;
}

model ListCashMovementsResponse {
  movements: CashMovement[];
}

model ReviewLegacyCashLinkRequest {
  /** Must match the authenticated business. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  business_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  branch_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  session_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  terminal_id?: int64;

  /** Current manager PIN session. Never log this token. */
  @Onkt.required
  @maxLength(4096)
  operator_token: string;
}

/** Current identities and till scope only. The link rechecks authorization. */
model ReviewLegacyCashLinkResponse {
  @encode(string)
  business_id: int64;

  @encode(string)
  branch_id: int64;

  @encode(string)
  session_id: int64;

  @encode(string)
  terminal_id: int64;

  @encode(string)
  device_user_id: int64;

  @encode(string)
  manager_user_id: int64;

  @encode(string)
  manager_pos_user_id: int64;
}

/** Verifies an existing unkeyed cash posting. Never submits cash. */
model LinkLegacyCashMovementRequest {
  @Onkt.required
  @minLength(4)
  @maxLength(64)
  queue_id: string;

  /** Must match the authenticated business. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  business_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  branch_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  session_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  terminal_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  movement_id?: int64;

  /** Original posting type, one of drop, cash_out or cash_in. */
  @Onkt.required
  @maxLength(8)
  type: string;

  /** Positive decimal with at most three places. */
  @Onkt.required
  @maxLength(24)
  amount: string;

  /** The original currency verified by the manager. */
  @Onkt.required
  @minLength(3)
  @maxLength(3)
  currency: string;

  @Onkt.required
  @maxLength(2000)
  reason: string;

  /** Manager's supporting reference for the original posting. */
  @Onkt.required
  @maxLength(255)
  evidence: string;

  /** Current manager PIN session. Never log this token. */
  @Onkt.required
  @maxLength(4096)
  operator_token: string;
}

model LinkLegacyCashMovementResponse {
  queue_id: string;

  @encode(string)
  movement_id: int64;

  duplicate: boolean;
}
