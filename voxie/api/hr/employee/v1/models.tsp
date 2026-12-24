import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;
namespace hr.employee.v1;

/** EmployeePayload is an HR employee record. */
model EmployeePayload {
  /** Unique identifier for the employee record. */
  @encode(string)
  id: int64;

  /** Tenant owner this employee belongs to. */
  @encode(string)
  owner_id: int64;

  /** Linked user account ID. */
  @encode(string)
  user_id: int64;

  /** Department the employee is assigned to. */
  @encode(string)
  department_id: int64;

  /** Work location the employee reports to. */
  @encode(string)
  location_id: int64;

  /** Direct manager; absent if top-level. */
  @encode(string)
  manager_id?: int64;

  /** Employment arrangement (full_time | part_time | freelancer). */
  contract_type: string;

  /** Current employment status (active | probation | inactive | terminated). */
  status: string;

  /** Date the employee was hired (ISO-8601 format). */
  hire_date: string;

  /** End of probation period; absent if no probation (ISO-8601 format). */
  probation_end_date?: string;

  /** Date employment was terminated; absent if still employed (ISO-8601 format). */
  termination_date?: string;

  /** Pay rate per hour for hourly employees; absent if salaried only. */
  hourly_rate?: float64;

  /** Monthly gross salary; absent if hourly only. */
  monthly_salary?: float64;

  /** ISO-4217 currency code for compensation (e.g. "USD"). */
  currency: string;

  /** Assigned work schedule; absent if using department default. */
  @encode(string)
  work_schedule_id?: int64;

  /** How the employee account was created (hr_created | invite_link). */
  account_creation_mode: string;

  /** Employee's job title or position name. */
  job_title: string;

  /** Unix timestamp when this record was created. */
  @encode(string)
  created_at: int64;

  /** Unix timestamp when this record was last updated. */
  @encode(string)
  updated_at: int64;
}

model ListEmployeesRequest {
  /** Filter by department; absent to include all departments. */
  @query("department_id")
  @encode(string)
  department_id?: int64;

  /** Filter by location; absent to include all locations. */
  @query("location_id")
  @encode(string)
  location_id?: int64;

  /** Filter by employment status; absent to include all statuses. */
  @query("status")
  status?: string;

  /** Maximum number of records to return. */
  @query("limit")
  limit: int32;

  /** Number of records to skip for pagination. */
  @query("offset")
  offset: int32;
}

model ListEmployeesResponse {
  /** Page of employee records matching the filters. */
  employees: EmployeePayload[];

  /** Total number of employees matching the filters. */
  total: int64;

  /** Limit that was applied. */
  limit: int32;

  /** Offset that was applied. */
  offset: int32;
}
