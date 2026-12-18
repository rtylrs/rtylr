import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace erp.recipe.v1;

@route("/erp/recipe/v1")
interface RecipeService {
  @get
  @route("/recipes/{product_id}")
  getRecipe(...GetRecipeRequest): GetRecipeResponse;

  @put
  @route("/recipes/{product_id}")
  saveRecipe(...SaveRecipeRequest): SaveRecipeResponse;
}
