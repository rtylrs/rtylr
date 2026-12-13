import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.supplier.v1;

/** RegisterSupplier is what a Register step shows of a supplier: enough to pick one, nothing from its account. */
model RegisterSupplier {
  @encode(string)
  id: int64;

  name: string;

  /** phone helps the cashier tell two suppliers with similar names apart. */
  phone: string;
}

model ListRegisterSuppliersRequest {
  /** location_id is the till's location; Use the Register is checked there. */
  @Onkt.required
  @minValueExclusive(0)
  @query("location_id")
  @encode(string)
  location_id: int64;

  /** query matches part of the supplier name. Empty lists every active supplier. */
  @query("query")
  query?: string;

  /** page is the 1-based page number. */
  @query("page")
  page?: int32;

  /** page_size is the number of rows to return, at most 100. */
  @query("page_size")
  page_size?: int32;
}

model ListRegisterSuppliersResponse {
  suppliers: RegisterSupplier[];
  has_more: boolean;
}

model CreateRegisterSupplierRequest {
  /** location_id is the till's location; Use the Register is checked there. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  location_id: int64;

  /** name is what the cashier typed. The manager completes the rest later. */
  @Onkt.required
  name: string;

  phone?: string;

  /** operator_token is the token verify-pin returned to the employee adding the supplier; their own Use the Register is checked. Sensitive: do not log this field. */
  operator_token?: string;
}

model CreateRegisterSupplierResponse {
  supplier: RegisterSupplier;

  /** created is false when an active supplier with this name already existed and was returned instead. */
  created: boolean;
}
