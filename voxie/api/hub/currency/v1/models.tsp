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
