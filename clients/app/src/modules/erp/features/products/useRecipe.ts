import { createOneKitClient, getOneKitErrorMessage } from '@voxire/api';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { RecipeServiceClient } from '@voxire/voxie/erp/recipe/v1/client';
import type { Recipe, RecipeLine, SaveRecipeLine } from '@voxire/voxie/erp/recipe/v1/types';

const recipeClient = createOneKitClient(RecipeServiceClient, 'erp');

export type { Recipe, RecipeLine };

export interface SaveRecipeInput {
  baseVersion: number;
  lines: SaveRecipeLine[];
}

const recipeKey = (productId: string) => ['recipe', productId] as const;

export function useRecipe(productId: string) {
  return useQuery<Recipe>({
    queryKey: recipeKey(productId),
    queryFn: async () => {
      const response = await recipeClient.getRecipe({ productId });
      return response.recipe ?? { productId, version: 0, lines: [] };
    },
    enabled: productId !== '',
  });
}

export function useSaveRecipe(productId: string) {
  const qc = useQueryClient();
  return useMutation<Recipe, unknown, SaveRecipeInput>({
    mutationFn: async ({ baseVersion, lines }) => {
      const response = await recipeClient.saveRecipe({ productId, body: { baseVersion, lines } });
      return response.recipe ?? { productId, version: baseVersion, lines: [] };
    },
    onSuccess: (recipe) => qc.setQueryData(recipeKey(productId), recipe),
  });
}

function statusOf(error: unknown): number | undefined {
  if (typeof error !== 'object' || error === null || !('statusCode' in error)) return undefined;
  const status = (error as { statusCode?: unknown }).statusCode;
  return typeof status === 'number' ? status : undefined;
}

// The server's reasons for refusing a recipe, matched to the strings shown
// for them. Anything else gets the generic message.
const REFUSAL_KEYS: ReadonlyArray<[string, string]> = [
  ['an ingredient has its own recipe', 'erp.products.recipe.errors.ingredientHasRecipe'],
  ['the product is an ingredient of another recipe', 'erp.products.recipe.errors.usedAsIngredient'],
  ['ingredient not found', 'erp.products.recipe.errors.ingredientNotFound'],
  ['ingredient quantity must be above zero', 'erp.products.recipe.errors.invalidQuantity'],
  ['recipe has too many lines', 'erp.products.recipe.errors.tooManyLines'],
];

/** The locale key explaining why a save failed. */
export function recipeSaveErrorKey(error: unknown): string {
  const status = statusOf(error);
  if (status === 409) return 'erp.products.recipe.errors.conflict';
  if (status === 400) {
    // The server's reason is in the JSON body; getOneKitErrorMessage reads it
    // there and falls back to the error's own message.
    const message = getOneKitErrorMessage(error, '').toLowerCase();
    const match = REFUSAL_KEYS.find(([reason]) => message.includes(reason));
    if (match) return match[1];
  }
  return 'erp.products.recipe.errors.saveFailed';
}

// The largest quantity the stock columns hold: decimal(14,3), as the server's
// recipe.MaxQuantity.
const MAX_RECIPE_QUANTITY = 99_999_999_999.999;

/**
 * Reads a quantity typed by the user: above zero and within the stock
 * columns, with at most the three decimals the stock ledger keeps. Latin or Arabic-Indic digits, and a point,
 * comma or Arabic decimal mark. Returns null when it is not one.
 */
export function parseRecipeQuantity(text: string): number | null {
  const latin = text
    .trim()
    .replace(/[٠-٩]/g, (d) => String(d.charCodeAt(0) - 0x0660))
    .replace(/[۰-۹]/g, (d) => String(d.charCodeAt(0) - 0x06f0))
    .replace(/[,٫]/, '.');
  if (!/^\d+(\.\d{1,3})?$/.test(latin)) return null;
  const value = Number(latin);
  return Number.isFinite(value) && value > 0 && value <= MAX_RECIPE_QUANTITY ? value : null;
}
