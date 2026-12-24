import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace hr.employee.v1;

/** EmployeeService defines HR employee endpoints. */
@route("/hr/employee/v1")
interface EmployeeService {
  /** ListEmployees returns employees with optional filters. */
  @get
  @route("/employees")
  listEmployees(...ListEmployeesRequest): ListEmployeesResponse;
}
