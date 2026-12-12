import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.supplier.v1;

/** SupplierService lets the POS Register pick or add a supplier under Use the Register, without Operations access. */
@route("/pos/supplier/v1")
interface SupplierService {
  /** Lists active suppliers by name for a Register step. */
  @get
  @route("/suppliers")
  listRegisterSuppliers(...ListRegisterSuppliersRequest): ListRegisterSuppliersResponse;

  /** Adds a supplier by name from the Register, or returns the active one that already has that name. */
  @post
  @route("/suppliers")
  createRegisterSupplier(@body body: CreateRegisterSupplierRequest): CreateRegisterSupplierResponse;
}
