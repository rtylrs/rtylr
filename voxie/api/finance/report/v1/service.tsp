import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace finance.report.v1;

/** ReportService defines finance reporting endpoints. */
@route("/finance/report/v1")
interface ReportService {
  @get
  @route("/pl")
  getPLReport(...GetPLReportRequest): GetPLReportResponse;

  @get
  @route("/tax")
  getTaxReport(...GetTaxReportRequest): GetTaxReportResponse;

  @get
  @route("/expense-categories")
  listExpenseCategoryDetails(
    ...ListExpenseCategoryDetailsRequest,
  ): ListExpenseCategoryDetailsResponse;

  @post
  @route("/expense-categories")
  createExpenseCategoryDetail(
    ...CreateExpenseCategoryDetailRequest,
  ): CreateExpenseCategoryDetailResponse;

  @get
  @route("/tax-config")
  listTaxConfig(...ListTaxConfigRequest): ListTaxConfigResponse;

  /** Adds a rate. When it is the default, the previous default stops being one. */
  @post
  @route("/tax-config")
  createTaxConfig(...CreateTaxConfigRequest): CreateTaxConfigResponse;

  /**
   * Makes a rate the default new invoice lines start with. Exactly one rate of
   * the business is the default afterwards; there is no way to have none.
   */
  @post
  @route("/tax-config/{id}/default")
  setDefaultTaxConfig(
    ...SetDefaultTaxConfigRequest,
  ): SetDefaultTaxConfigResponse;
}
