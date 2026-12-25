export type StockBadge = {
  key: "inStock" | "oversold";
  stock: string;
};

const formatQuantity = (quantity: number) =>
  Number.isInteger(quantity)
    ? String(quantity)
    : quantity.toFixed(3).replace(/\.?0+$/, "");

/**
 * Sales are never refused for stock (offline replays included), so on-hand can
 * fall below zero. Show how far it is oversold instead of a negative count.
 */
export const stockBadge = (stock: number): StockBadge => {
  const rounded = Math.round(stock * 1000) / 1000;
  return rounded < 0
    ? { key: "oversold", stock: formatQuantity(-rounded) }
    : { key: "inStock", stock: formatQuantity(Math.abs(rounded)) };
};
