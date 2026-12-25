import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace finance.settings.v1;

/** FinanceSettingsService keeps the Finance defaults of the caller's business. */
@route("/finance/settings/v1")
interface FinanceSettingsService {
  /** Reads the settings. Any member with Finance access may read them. */
  @get
  @route("/settings")
  getFinanceSettings(...GetFinanceSettingsRequest): FinanceSettings;

  /** Saves the settings. Owners, admins and holders of finance:settings:manage only. */
  @put
  @route("/settings")
  updateFinanceSettings(...UpdateFinanceSettingsRequest): FinanceSettings;
}
