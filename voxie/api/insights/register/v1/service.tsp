import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace insights.register.v1;

/** RegisterService defines insights reports for money and stock handled at the POS till. */
@route("/insights/register/v1")
interface RegisterService {
  /** Lists POS locations belonging to the signed-in business for report filtering. */
  @get
  @route("/locations")
  listRegisterLocations(
    ...ListRegisterLocationsRequest,
  ): ListRegisterLocationsResponse;

  /** Returns register cash out totals and grouped breakdown for a date range and optional location. */
  @get
  @route("/cash-out")
  getCashOutReport(...GetCashOutReportRequest): GetCashOutReportResponse;

  /** Returns drawer differences (counted minus expected at session close) grouped by cashier. */
  @get
  @route("/drawer-differences")
  getDrawerDifferencesReport(
    ...GetDrawerDifferencesReportRequest,
  ): GetDrawerDifferencesReportResponse;

  /** Returns estimated wasted stock cost grouped by product or location. */
  @get
  @route("/waste-cost")
  getWasteCostReport(
    ...GetWasteCostReportRequest,
  ): GetWasteCostReportResponse;
}
