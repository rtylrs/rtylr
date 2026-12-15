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
