import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace hub.currency.v1;

/** CurrencyService manages the cash currencies a business accepts. */
@route("/hub/currency/v1")
interface CurrencyService {
  /** Reads the business's Register rate review threshold. */
  @get
  @route("/settings")
  getCurrencySettings(...GetCurrencySettingsRequest): CurrencySettings;

  /** Changes the threshold for future Register rate reviews. */
  @put
  @route("/settings")
  setCurrencySettings(...SetCurrencySettingsRequest): CurrencySettings;

  /** Lists the base currency and every other currency the business accepts. */
  @get
  @route("/currencies")
  listCurrencies(...ListCurrenciesRequest): ListCurrenciesResponse;

  /** Lists every cash currency a business may accept, the same list addCurrency checks against. */
  @get
  @route("/supported-currencies")
  listSupportedCurrencies(
    ...ListSupportedCurrenciesRequest,
  ): ListSupportedCurrenciesResponse;

  /** Accepts one more currency. Adding one already accepted changes nothing. */
  @post
  @route("/currencies")
  addCurrency(...AddCurrencyRequest): AddCurrencyResponse;

  /** Stops accepting a currency. The base currency cannot be removed. */
  @delete
  @route("/currencies/{code}")
  removeCurrency(...RemoveCurrencyRequest): RemoveCurrencyResponse;

  /** Lists the rate in use for each accepted currency besides the base. */
  @get
  @route("/rates")
  listExchangeRates(...ListExchangeRatesRequest): ListExchangeRatesResponse;

  /** Overrides the rate for a currency. The override stays until cleared. */
  @put
  @route("/rates/{code}")
  setExchangeRate(...SetExchangeRateRequest): SetExchangeRateResponse;

  /** Clears an override, so the automatic rate is used again. */
  @delete
  @route("/rates/{code}/override")
  clearExchangeRate(...ClearExchangeRateRequest): ClearExchangeRateResponse;

  /** Lists the changes to a currency's rate, newest first. */
  @get
  @route("/rates/{code}/changes")
  listExchangeRateChanges(
    ...ListExchangeRateChangesRequest,
  ): ListExchangeRateChangesResponse;
}
