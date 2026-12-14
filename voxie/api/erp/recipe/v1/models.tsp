import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace erp.recipe.v1;

/** One ingredient of a recipe, in the ingredient's own unit, for one unit of the product. */
model RecipeLine {
  @encode(string)
  ingredient_product_id: int64;

  ingredient_name: string;
  ingredient_unit: string;

  /** False when the ingredient does not track stock, so nothing is taken out for it. */
  ingredient_tracks_inventory: boolean;

  /** Up to three decimals, like the stock ledger. */
  quantity: float64;
}

/** The current recipe of a product. Version 0 with no lines means it has none. */
model Recipe {
  @encode(string)
  product_id: int64;

  version: int64;
  lines: RecipeLine[];

  /** When the current version was saved; empty when there has never been a recipe. */
  updated_at: string;
}

model GetRecipeRequest {
  @minValueExclusive(0)
  @encode(string)
  product_id: int64;
}

model GetRecipeResponse {
  recipe: Recipe;
}

model SaveRecipeLine {
  @encode(string)
  ingredient_product_id: int64;

  quantity: float64;
}

model SaveRecipeBody {
  /** The version the editor started from; a newer saved version is a conflict. */
  base_version: int64;

  /** No lines removes the recipe. */
  lines: SaveRecipeLine[];
}

model SaveRecipeRequest {
  @minValueExclusive(0)
  @encode(string)
  product_id: int64;

  body: SaveRecipeBody;
}

model SaveRecipeResponse {
  recipe: Recipe;
}
