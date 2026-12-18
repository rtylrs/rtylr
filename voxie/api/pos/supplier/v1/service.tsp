import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.supplier.v1;

/** SupplierService lets the POS Register pick or add a supplier under Use the Register, without Operations access. */
@route("/pos/supplier/v1")
interface SupplierService {
  /** Lists active suppliers by name for a Register step. Send the PIN employee's token from verify-pin in the X-POS-Operator-Token header (OneKit contracts cannot declare headers yet, and a query parameter would put the token in URLs); without it the device account must hold Use the Register. */
  @get
  @route("/suppliers")
  listRegisterSuppliers(...ListRegisterSuppliersRequest): ListRegisterSuppliersResponse;

  /** Adds a supplier by name from the Register, or returns the active one that already has that name. The PIN employee token goes in the body as operator_token. */
  @post
  @route("/suppliers")
  createRegisterSupplier(@body body: CreateRegisterSupplierRequest): CreateRegisterSupplierResponse;
}
