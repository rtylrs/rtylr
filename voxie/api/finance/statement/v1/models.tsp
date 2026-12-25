import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace finance.statement.v1;

model GetBalanceSheetRequest {
  /** as_of is the date to report, YYYY-MM-DD. Empty means today. */
  @query("as_of")
  as_of: string;
}

model GetBalanceSheetResponse {
  /** total_assets sums the asset lines. */
  total_assets: float64;

  /** total_liabilities sums the liability lines. */
  total_liabilities: float64;

  /** total_equity sums the equity lines plus net_income. */
  total_equity: float64;

  /**
   * cash_balance is the balance recorded on the business's bank accounts.
   * It is shown beside the statement, not added to it.
   */
  cash_balance: float64;

  /**
   * accounts_receivable is what open invoices are still owed. The ledger
   * records invoices when paid, so this is not in total_assets.
   */
  accounts_receivable: float64;

  /** accounts_payable is what unpaid bills still owe. Not in total_liabilities. */
  accounts_payable: float64;

  /**
   * inventory_value is the stock on hand today at cost, the same total as the
   * ERP inventory valuation. It is shown beside the statement, not added to
   * it, and is absent when the business holds no valued stock.
   */
  inventory_value?: float64;

  /** as_of is the date the figures are for. */
  as_of: string;

  /**
   * lines are the asset, liability and equity accounts with a balance on
   * as_of, each its opening balance plus the journal lines posted by then.
   */
  lines: BalanceSheetLine[];

  /**
   * net_income is revenue less expenses posted up to as_of. It is part of
   * total_equity and has no account of its own.
   */
  net_income: float64;
}

/** BalanceSheetLine is one ledger account's balance on the report date. */
model BalanceSheetLine {
  /** account_id is the ledger account. */
  @encode(string)
  account_id: int64;

  /** code is the account code, empty when the account has none. */
  code: string;

  /** name is the account name. */
  name: string;

  /** type is asset, liability or equity. */
  type: string;

  /** amount is the account balance, positive on its normal side. */
  amount: float64;
}

model GetCashFlowRequest {
  @query("period")
  period: string;
}

model GetCashFlowResponse {
  period: string;
  operating_inflow: float64;
  operating_outflow: float64;
  net_operating: float64;
  net_cash_flow: float64;
}

model GetDailyCashFlowRequest {
  /** period is the current month, quarter or year. Empty means month. */
  @query("period")
  period: string;
}

/**
 * GetDailyCashFlowResponse is the money in and out on each day of the period,
 * the figures Insights charts as cash flow.
 */
model GetDailyCashFlowResponse {
  /** inflows sums the days' inflow. */
  inflows: float64;

  /** outflows sums the days' outflow. */
  outflows: float64;

  /** net is inflows less outflows. */
  net: float64;

  /** days holds one entry per calendar day of the period, oldest first. */
  days: DailyCashFlow[];
}

/** DailyCashFlow is one day's money in and out. */
model DailyCashFlow {
  /** date is the day, YYYY-MM-DD. */
  date: string;

  /** inflow is the total of invoices paid that day. */
  inflow: float64;

  /** outflow is the total of approved expenses dated that day. */
  outflow: float64;

  /** net is inflow less outflow. */
  net: float64;
}
