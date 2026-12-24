import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace hub.currency.v1;

/** A cash currency the business accepts at the till. */
model AcceptedCurrency {
  /** ISO 4217 code, for example USD, LBP or KWD. */
  @Onkt.required
  code: string;

  /** Decimal places its amounts carry: 2 for USD, 3 for KWD, 0 for JPY. */
  @minValue(0)
  @maxValue(4)
  minor_units: int32;

  /** True for the business's base currency, which is always accepted. */
  is_base: boolean;
}

/** A cash currency a business may choose to accept. */
model SupportedCurrency {
  /** ISO 4217 code, for example USD, LBP or KWD. */
  @Onkt.required
  code: string;

  /** Decimal places its amounts carry: 2 for USD, 3 for KWD, 0 for JPY. */
  @minValue(0)
  @maxValue(4)
  minor_units: int32;
}

model ListSupportedCurrenciesRequest {}

model ListSupportedCurrenciesResponse {
  /** Every active ISO 4217 cash currency, sorted by code. A fixed list of about 160. */
  @Onkt.required
  currencies: SupportedCurrency[];
}

model ListCurrenciesRequest {}

model ListCurrenciesResponse {
  /** The base currency first, then the others in the order they were added. */
  @Onkt.required
  currencies: AcceptedCurrency[];
}

model AddCurrencyRequest {
  @Onkt.required
  @pattern("^[A-Za-z]{3}$")
  code: string;
}

model AddCurrencyResponse {
  @Onkt.required
  currency: AcceptedCurrency;
}

model RemoveCurrencyRequest {
  @pattern("^[A-Za-z]{3}$")
  code: string;
}

model RemoveCurrencyResponse {
  message: string;
}

/**
 * The rate a business uses for one currency it accepts. A rate is how much of
 * the currency one unit of the base currency buys: with a USD base, LBP is
 * 89500. Rates are decimal strings so no digit is lost.
 */
model ExchangeRate {
  @Onkt.required
  code: string;

  @minValue(0)
  @maxValue(4)
  minor_units: int32;

  /** The rate in use: the override when set, otherwise the latest automatic rate. Absent while none is known. */
  rate?: string;

  /** "manual" while an override is set, "auto" for the daily rate, "none" before any rate is known. */
  @Onkt.required
  source: string;

  /** The latest automatic rate, kept while an override is in use. */
  auto_rate?: string;

  /** When a manager set the override in use, or when the daily refresh last fetched the automatic rate in use, RFC 3339. */
  rate_at?: string;
}

/** One change to the rate in use, as the change log keeps it. */
model ExchangeRateChange {
  @encode(string)
  id: int64;

  previous_rate?: string;
  rate?: string;

  /** "auto", "manual" or "manual_cleared". */
  @Onkt.required
  source: string;

  @encode(string)
  changed_by?: int64;

  @Onkt.required
  changed_at: string;
}

model ListExchangeRatesRequest {}

model ListExchangeRatesResponse {
  @Onkt.required
  base_currency: string;

  /** One per accepted currency besides the base, in the order they were added. */
  @Onkt.required
  rates: ExchangeRate[];
}

model SetExchangeRateRequest {
  @pattern("^[A-Za-z]{3}$")
  code: string;

  @Onkt.required
  @pattern("^[0-9]{1,14}$|^[0-9]{1,14}[.][0-9]{1,10}$")
  rate: string;
}

model SetExchangeRateResponse {
  @Onkt.required
  rate: ExchangeRate;
}

model ClearExchangeRateRequest {
  @pattern("^[A-Za-z]{3}$")
  code: string;
}

model ClearExchangeRateResponse {
  @Onkt.required
  rate: ExchangeRate;
}

model ListExchangeRateChangesRequest {
  @pattern("^[A-Za-z]{3}$")
  code: string;

  @query
  @minValue(1)
  @maxValue(100)
  page_size?: int32;

  /** Returns changes older than this id, for the next page. */
  @query
  @encode(string)
  before_id?: int64;
}

model ListExchangeRateChangesResponse {
  /** Newest first. */
  @Onkt.required
  changes: ExchangeRateChange[];

  /** Pass as before_id for the next page; absent on the last page. */
  @encode(string)
  next_before_id?: int64;
}

model GetCurrencySettingsRequest {}

model SetCurrencySettingsRequest {
  /** Flag a till rate only when its percentage gap exceeds this value. */
  @Onkt.required
  @pattern("^[0-9]{1,3}$|^[0-9]{1,3}[.][0-9]{1,2}$")
  register_rate_gap_percent: string;
}

model CurrencySettings {
  /** Exact percentage from 0 to 999.99. Defaults to 5 before the first save. */
  @Onkt.required
  register_rate_gap_percent: string;
}
