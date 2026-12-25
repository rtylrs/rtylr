import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace hr.employees.payroll.runs.v1;

/** PayrollEntryPayload is a single employee's computed pay for a payroll run. */
model PayrollEntryPayload {
  /** Unique identifier for the payroll entry. */
  @encode(string)
  id: int64;

  /** Tenant owner this entry belongs to. */
  @encode(string)
  owner_id: int64;

  /** Payroll run this entry is part of. */
  @encode(string)
  payroll_run_id: int64;

  /** Employee this entry compensates. */
  @encode(string)
  employee_id: int64;

  /** Gross base pay for the period. */
  base_pay: float64;

  /** Compensation for overtime hours worked. */
  overtime_pay: float64;

  /** Total deductions applied (tax, insurance, etc.). */
  deductions: float64;

  /** Additional bonuses awarded in this period. */
  bonuses: float64;

  /** Final take-home pay after deductions and bonuses. */
  net_pay: float64;

  /** Total regular hours worked in the period. */
  hours_worked: float64;

  /** Total overtime hours worked in the period. */
  overtime_hours: float64;

  /** Unix timestamp when this record was created. */
  @encode(string)
  created_at: int64;

  /** Unix timestamp when this record was last updated. */
  @encode(string)
  updated_at: int64;
}

/** PayrollRunPayload is a payroll run covering one pay period. */
model PayrollRunPayload {
  /** Unique identifier for the payroll run. */
  @encode(string)
  id: int64;

  /** Tenant owner this run belongs to. */
  @encode(string)
  owner_id: int64;

  /** Start of the pay period (ISO-8601 date). */
  period_start: string;

  /** End of the pay period (ISO-8601 date). */
  period_end: string;

  /** Workflow status (draft | in_review | approved | exported). */
  status: string;

  /** Employee who initiated the payroll run. */
  @encode(string)
  created_by: int64;

  /** Employee who approved the run; absent if not yet approved. */
  @encode(string)
  approved_by?: int64;

  /** Unix timestamp when the run was exported; absent if not yet exported. */
  @encode(string)
  exported_at?: int64;

  /** Sum of all entry gross pay amounts in this run. */
  total_gross: float64;

  /** Sum of all entry net pay amounts in this run. */
  total_net: float64;

  /** Individual payroll entries included in this run. */
  entries: PayrollEntryPayload[];

  /** Number of employees paid in this run. Set only by lists asked for with `summary=true`, which leave `entries` empty. */
  employee_count?: int64;

  /** Unix timestamp when this record was created. */
  @encode(string)
  created_at: int64;

  /** Unix timestamp when this record was last updated. */
  @encode(string)
  updated_at: int64;
}

model ListPayrollRunsRequest {}

model ListPayrollRunsResponse {
  /** Page of payroll runs. */
  runs: PayrollRunPayload[];

  /** Total number of payroll runs across all pages. */
  total: int64;

  /** Page size used for this request. */
  limit: int32;

  /** Offset used for this request. */
  offset: int32;
}

model TriggerPayrollRunRequest {
  /** Start of the pay period to process (ISO-8601 date). */
  @Onkt.required
  period_start: string;

  /** End of the pay period to process (ISO-8601 date). */
  @Onkt.required
  period_end: string;
}

model TriggerPayrollRunResponse {
  /** The newly created payroll run with computed entries. */
  run: PayrollRunPayload;
}

model ApprovePayrollRunRequest {
  /** ID of the payroll run to approve. */
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

model ApprovePayrollRunResponse {
  /** The approved payroll run. */
  run: PayrollRunPayload;
}

model ExportPayrollRequest {
  /** ID of the payroll run to export. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  run_id?: int64;
}

model ExportPayrollResponse {
  /** Unique identifier for the generated export batch. */
  batch_id: string;
}
