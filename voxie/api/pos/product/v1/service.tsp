import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.product.v1;

/** ProductService lets the POS Register pick a product under Use the Register, without Operations access. */
@route("/pos/product/v1")
interface ProductService {
  /** Lists active products for a Register step, supplies first, then by name. Send the PIN employee's token from verify-pin in the X-POS-Operator-Token header (OneKit contracts cannot declare headers yet, and a query parameter would put the token in URLs); without it the device account must hold Use the Register. */
  @get
  @route("/products")
  listRegisterProducts(...ListRegisterProductsRequest): ListRegisterProductsResponse;
}
