import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace hub.currency.v1;

/** CurrencyService manages the cash currencies a business accepts. */
@route("/hub/currency/v1")
interface CurrencyService {
  /** Lists the base currency and every other currency the business accepts. */
  @get
  @route("/currencies")
  listCurrencies(...ListCurrenciesRequest): ListCurrenciesResponse;

  /** Accepts one more currency. Adding one already accepted changes nothing. */
  @post
  @route("/currencies")
  addCurrency(...AddCurrencyRequest): AddCurrencyResponse;

  /** Stops accepting a currency. The base currency cannot be removed. */
  @delete
  @route("/currencies/{code}")
  removeCurrency(...RemoveCurrencyRequest): RemoveCurrencyResponse;
}
