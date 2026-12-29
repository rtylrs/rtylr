import { useState } from 'react';
import type { Product } from '../../features/products/useProducts';

export interface ProductChoices {
  /** Keeps the product just picked, so its picker can still name it later. */
  remember: (productId: string) => void;
  /** The listed products, led by the one already chosen when the list no longer holds it. */
  optionsFor: (productId: string) => Product[];
}

/**
 * For a picker whose options are one page of a product search. Without this, the
 * next search drops the chosen product from the options: the picker reads as
 * empty while the form still holds, and sends, its id.
 */
export function useProductChoices(listed: Product[]): ProductChoices {
  const [chosen, setChosen] = useState<ReadonlyMap<string, Product>>(new Map());

  return {
    remember: (productId) => {
      const product = listed.find((row) => row.id === productId);
      if (product) setChosen((prev) => new Map(prev).set(productId, product));
    },
    optionsFor: (productId) => {
      const product = chosen.get(productId);
      if (!product || listed.some((row) => row.id === productId)) return listed;
      return [product, ...listed];
    },
  };
}
