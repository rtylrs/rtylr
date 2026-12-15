import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;
using common.pagination.v1;

namespace insights.register.v1;

/** CurrencyAmount carries an exact decimal monetary total in one currency. */
model CurrencyAmount {
  /** ISO 4217 currency code (e.g. USD, LBP, KWD). */
  currency: string;

  /** Exact decimal string formatted to minor_units decimals. */
  amount: string;

  /** Number of decimal places for currency (0 for JPY, 2 for USD, 3 for KWD/BHD/OMR/JOD). */
  @minValue(0)
  @maxValue(3)
  minor_units: int32;
}

/** RegisterLocation is one POS location selectable as a report filter. */
model RegisterLocation {
  /** id is the POS location identifier. */
  @encode(string)
  id: int64;

  /** name is the location name. */
  name: string;

  /** is_active reports whether the location is active. */
  is_active: boolean;

  /** currency is the location's currency code, or empty when it inherits the business default. */
  currency: string;
}

/** CashOutGroup is one grouped row in the register cash out report. */
model CashOutGroup {
  /** Stable key for the group: type code, or entity id ("0" when unassigned). */
  key: string;

  /** Display label from the business catalog or raw type key; empty when unassigned. */
  label: string;

  /** True when the group holds entries with no category, supplier, or location. */
  is_unassigned: boolean;

  /** Number of matching cash out entries in this group. */
  entry_count: int32;

  /** Exact totals per currency in this group, sorted by currency code. */
  totals: CurrencyAmount[];

  /** Exact stored base_amount totals per base currency in this group. */
  base_totals: CurrencyAmount[];

  /** Number of entries in this group that had no stored base_amount. */
  missing_base_amount_count: int32;
}

/** ListRegisterLocationsRequest requests the business's POS locations for filtering. */
model ListRegisterLocationsRequest {
  /** 1-based page number. */
  @query("page")
  page?: int32;

  /** Maximum number of locations per page. */
  @query("limit")
  limit?: int32;
}

/** ListRegisterLocationsResponse returns paginated POS locations. */
model ListRegisterLocationsResponse {
  /** locations are the POS locations belonging to the business. */
  locations: RegisterLocation[];

  /** pagination holds page metadata. */
  pagination: PaginationResponse;
}

/** GetCashOutReportRequest requests the register cash out report. */
model GetCashOutReportRequest {
  /** Inclusive start date (YYYY-MM-DD) in the business's reporting time zone. */
  @query("from")
  from?: string;

  /** Inclusive end date (YYYY-MM-DD) in the business's reporting time zone. */
  @query("to")
  to?: string;

  /** Optional POS location filter; must belong to the signed-in business. */
  @query("location_id")
  @encode(string)
  location_id?: int64;

  /** Grouping dimension: type, category, supplier, or location. Defaults to type. */
  @query("group_by")
  group_by?: string;

  /** 1-based page number. */
  @query("page")
  page?: int32;

  /** Maximum number of groups per page. */
  @query("limit")
  limit?: int32;
}

/** GetCashOutReportResponse returns exact cash out totals and paginated grouped rows. */
model GetCashOutReportResponse {
  /** Resolved inclusive start date (YYYY-MM-DD) in timezone. */
  from: string;

  /** Resolved inclusive end date (YYYY-MM-DD) in timezone. */
  to: string;

  /** Business reporting time zone used to bound the date range. */
  timezone: string;

  /** Grouping dimension returned (type, category, supplier, or location). */
  group_by: string;

  /** Total number of matching cash out entries in the filtered window. */
  entry_count: int32;

  /** Exact totals per currency across all matching entries, sorted by currency code. */
  totals: CurrencyAmount[];

  /** Exact stored base_amount totals across all matching entries that recorded one. */
  base_totals: CurrencyAmount[];

  /** Number of matching entries with no stored base_amount. */
  missing_base_amount_count: int32;

  /** Paginated grouped cash out rows. */
  groups: CashOutGroup[];

  /** pagination holds page metadata for groups. */
  pagination: PaginationResponse;
}

/** DrawerCurrencyDifference reports exact over, short, and net drawer differences in one currency. */
model DrawerCurrencyDifference {
  /** ISO 4217 currency code. */
  currency: string;

  /** Number of decimal places for currency (0 for JPY, 2 for USD, 3 for KWD/BHD/OMR/JOD). */
  @minValue(0)
  @maxValue(3)
  minor_units: int32;

  /** Total positive (counted > expected) amount across counted closes, as an exact non-negative decimal string. */
  over_amount: string;

  /** Total negative (counted < expected) magnitude across counted closes, as an exact non-negative decimal string. */
  short_amount: string;

  /** Net difference (over_amount minus short_amount), as an exact signed decimal string. */
  net_amount: string;

  /** Number of counted currency closes that were over (difference > 0). */
  over_count: int32;

  /** Number of counted currency closes that were short (difference < 0). */
  short_count: int32;

  /** Number of counted currency closes with zero difference. */
  exact_count: int32;
}

/** CashierDrawerDifference summarizes counted drawer differences for one cashier. */
model CashierDrawerDifference {
  /** Stable cashier key (e.g. "user:1002", "pos_user:50", or "unassigned"). */
  cashier_key: string;

  /** Cashier display name from POS roster or business directory; empty when unassigned. */
  cashier_name: string;

  /** True when the session had no identifiable cashier in this business. */
  is_unassigned: boolean;

  /** Number of counted closed sessions for this cashier in the range. */
  session_count: int32;

  /** Exact over, short, and net totals per currency, sorted by currency code. */
  currencies: DrawerCurrencyDifference[];
}

/** GetDrawerDifferencesReportRequest requests drawer differences by cashier. */
model GetDrawerDifferencesReportRequest {
  /** Inclusive start date (YYYY-MM-DD) in the business's reporting time zone. */
  @query("from")
  from?: string;

  /** Inclusive end date (YYYY-MM-DD) in the business's reporting time zone. */
  @query("to")
  to?: string;

  /** Optional POS location filter; must belong to the signed-in business. */
  @query("location_id")
  @encode(string)
  location_id?: int64;

  /** 1-based page number. */
  @query("page")
  page?: int32;

  /** Maximum number of cashiers per page. */
  @query("limit")
  limit?: int32;
}

/** GetDrawerDifferencesReportResponse returns drawer differences overall and paginated by cashier. */
model GetDrawerDifferencesReportResponse {
  /** Resolved inclusive start date (YYYY-MM-DD) in timezone. */
  from: string;

  /** Resolved inclusive end date (YYYY-MM-DD) in timezone. */
  to: string;

  /** Business reporting time zone used to bound the date range. */
  timezone: string;

  /** Number of closed sessions with at least one recorded close count included in this report. */
  counted_sessions_count: int32;

  /** Number of open sessions in the period excluded because they are not closed yet. */
  open_sessions_excluded: int32;

  /** Number of closed sessions in the period excluded because they have no recorded close count. */
  uncounted_sessions_excluded: int32;

  /** Number of individual currency close-count rows left out because counted was null. */
  uncounted_currency_counts_excluded: int32;

  /** Exact overall over, short, and net totals per currency across all counted closes. */
  totals: DrawerCurrencyDifference[];

  /** Paginated drawer differences grouped by cashier. */
  cashiers: CashierDrawerDifference[];

  /** pagination holds page metadata for cashiers. */
  pagination: PaginationResponse;
}

/** WasteCostGroup summarizes wasted stock cost for one product or location. */
model WasteCostGroup {
  /** Stable group key (product id, location key, or "unassigned"). */
  key: string;

  /** Display label resolved from this business's catalog or locations; empty when unassigned. */
  label: string;

  /** True when the wasted row had no matching product or location in this business. */
  is_unassigned: boolean;

  /** Unit label for product-grouped rows (for example "kg", "L", "unit"); omitted when grouped by location. */
  unit?: string;

  /** Number of waste entries in this group. */
  entry_count: int32;

  /** Exact wasted quantity as a decimal string (populated when grouped by product). */
  quantity?: string;

  /** Exact waste cost totals per currency, sorted by currency code. */
  totals: CurrencyAmount[];

  /** Number of waste entries in this group with no available unit cost. */
  missing_cost_entry_count: int32;

  /** Number of waste entries in this group valued from an estimate (cost layer snapshot or current cost_price). */
  estimated_entry_count: int32;
}

/** GetWasteCostReportRequest requests wasted stock cost grouped by product or location. */
model GetWasteCostReportRequest {
  /** Inclusive start date (YYYY-MM-DD) in the business's reporting time zone. */
  @query("from")
  from?: string;

  /** Inclusive end date (YYYY-MM-DD) in the business's reporting time zone. */
  @query("to")
  to?: string;

  /** Optional POS location filter; must belong to the signed-in business. */
  @query("location_id")
  @encode(string)
  location_id?: int64;

  /** Grouping dimension: "product" (default) or "location". */
  @query("group_by")
  group_by?: string;

  /** 1-based page number. */
  @query("page")
  page?: int32;

  /** Maximum number of groups per page. */
  @query("limit")
  limit?: int32;
}

/** GetWasteCostReportResponse returns estimated wasted stock cost overall and paginated by group. */
model GetWasteCostReportResponse {
  /** Resolved inclusive start date (YYYY-MM-DD) in timezone. */
  from: string;

  /** Resolved inclusive end date (YYYY-MM-DD) in timezone. */
  to: string;

  /** Business reporting time zone used to bound the date range. */
  timezone: string;

  /** Applied grouping dimension ("product" or "location"). */
  group_by: string;

  /** Total number of waste entries in the filtered range. */
  entry_count: int32;

  /** Exact overall waste cost totals per currency across all costed entries. */
  totals: CurrencyAmount[];

  /** True when cost figures are estimated (no cost column exists on waste rows). */
  is_estimated: boolean;

  /** Number of waste entries valued from historical inventory_cost_layers at or before the waste timestamp. */
  cost_layer_entry_count: int32;

  /** Number of waste entries valued from today's erp_products.cost_price because no cost layer was available. */
  fallback_product_cost_entry_count: int32;

  /** Number of waste entries with no available unit cost (neither cost layer nor product cost_price). */
  missing_cost_entry_count: int32;

  /** Paginated waste cost groups sorted by largest cost / entry count. */
  groups: WasteCostGroup[];

  /** pagination holds page metadata for groups. */
  pagination: PaginationResponse;
}
