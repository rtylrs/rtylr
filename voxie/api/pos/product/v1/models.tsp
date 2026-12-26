import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.product.v1;

/** RegisterProduct is what a Register step shows of a product: enough to pick it for a purchase, waste or staff meal, and nothing about its prices or stock. */
model RegisterProduct {
  @encode(string)
  id: int64;

  name: string;

  /** sku helps the cashier tell two products with similar names apart. Empty when the product has none. */
  sku: string;

  /** unit is how the product is counted, such as pcs, kg or l. */
  unit: string;

  /** is_supply is true for a product the business uses but does not sell. Supplies come first in the list. */
  is_supply: boolean;
}

model ListRegisterProductsRequest {
  /** location_id is the till's location; Use the Register is checked there. */
  @Onkt.required
  @minValueExclusive(0)
  @query("location_id")
  @encode(string)
  location_id: int64;

  /** query matches part of the product name or SKU. Empty lists every active product. */
  @query("query")
  query?: string;

  /** takes_stock lists only products whose waste, staff meal or use in service takes something out of stock: products with counted stock, and menu items whose current recipe has a counted ingredient. */
  @query("takes_stock")
  takes_stock?: boolean;

  /** page is the 1-based page number. */
  @query("page")
  page?: int32;

  /** page_size is the number of rows to return, at most 100. */
  @query("page_size")
  page_size?: int32;
}

model ListRegisterProductsResponse {
  products: RegisterProduct[];
  has_more: boolean;
}
