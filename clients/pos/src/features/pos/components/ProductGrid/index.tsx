import React, { useCallback, useMemo, useState } from "react";
import { cdnImageUrl } from "@voxire/config";
import { motion } from "motion/react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { useCartStore } from "../../../../shared/stores/cartStore";
import { useSettingsStore } from "../../../../shared/stores/settingsStore";
import { buildMenuItemCartProduct } from "../../../../shared/utils/cart/cartProduct";
import { formatCurrency } from "../../../../shared/utils/format";
import { stockBadge } from "../../../../shared/utils/stockBadge";
import type { MenuItem } from "@voxire/voxie/pos/menu_item/v1/types";

type Product = MenuItem;
interface ProductGridProps {
  products: Product[];
  categories: string[];
}

const hasFiniteStock = (stock: unknown): stock is number =>
  typeof stock === "number" && Number.isFinite(stock);

interface ProductTileProps {
  product: Product;
  imageUrl?: string | null;
  inventoryEnabled: boolean;
  currency: string;
  onAdd: (product: Product) => void;
}

const isOutOfStockProduct = (product: Product): boolean =>
  product.trackInventory === true &&
  product.allowBackorder !== true &&
  hasFiniteStock(product.stock) &&
  product.stock <= 0;

// Memoized so typing in the search box only re-renders tiles whose visibility
// changed, not every image-bearing card in the catalog.
const ProductTile = React.memo<ProductTileProps>(function ProductTile({
  product,
  imageUrl,
  inventoryEnabled,
  currency,
  onAdd,
}) {
  const { t } = useTranslation();
  const outOfStock = isOutOfStockProduct(product);
  const unavailable = product.isActive === false || outOfStock;
  const stock = product.stock;
  const showStock =
    inventoryEnabled && product.trackInventory !== false && hasFiniteStock(stock);
  const badge = showStock ? stockBadge(stock) : null;
  return (
    <motion.button
      className={`flex min-h-[13rem] flex-col overflow-hidden rounded-xl bg-pos-card border border-pos-border text-start transition-colors hover:border-white/15 ${
        unavailable ? "opacity-50 cursor-not-allowed" : ""
      }`}
      onClick={() => onAdd(product)}
      whileTap={{ scale: 0.96 }}
      disabled={unavailable}
    >
      {imageUrl ? (
        <img
          src={imageUrl}
          alt={product.name}
          className="w-full aspect-[4/3] object-contain bg-white p-2"
          loading="lazy"
        />
      ) : (
        <div className="flex w-full aspect-[4/3] items-center justify-center bg-white/6 text-lg font-semibold text-pos-muted">
          {(product.name ?? '').slice(0, 1).toUpperCase()}
        </div>
      )}
      <div className="flex flex-1 flex-col gap-1.5 p-3">
        <span className="text-sm font-semibold text-pos-text leading-tight line-clamp-2">
          {product.name}
        </span>
        {product.sku && (
          <span className="truncate text-[10px] font-medium uppercase tracking-wide text-pos-muted/80">
            {product.sku}
          </span>
        )}
        <div className="mt-auto flex items-end justify-between gap-2">
          <span className="text-sm font-semibold text-pos-text">
            {formatCurrency(product.salePrice ?? 0, currency)}
          </span>
          {badge && (
            <span className="rounded-full bg-white/6 px-2 py-1 text-[10px] font-semibold text-pos-muted">
              {badge.key === "oversold"
                ? t("pos.products.oversold", { stock: badge.stock })
                : t("pos.products.inStock", { stock: badge.stock })}
            </span>
          )}
        </div>
        {unavailable && (
          <span className="text-[10px] text-destructive font-semibold">
            {outOfStock
              ? t("pos.products.outOfStock")
              : t("pos.products.unavailable")}
          </span>
        )}
      </div>
    </motion.button>
  );
});

// Sentinel for the "every category" tab; only its label is translated.
const ALL_CATEGORIES = "All";

const ProductGrid: React.FC<ProductGridProps> = ({ products, categories }) => {
  const { t } = useTranslation();
  const [activeCategory, setActiveCategory] = useState(ALL_CATEGORIES);
  const [search, setSearch] = useState("");
  const addItem = useCartStore((s) => s.addItem);
  const businessProfile = useSettingsStore((s) => s.businessProfile);
  const inventoryEnabled = useSettingsStore((s) => s.features.inventory);
  const currency = useSettingsStore((s) => s.currency);

  const allCategories = [ALL_CATEGORIES, ...categories];
  const isRetail = businessProfile === "retail";

  const searchTerm = search.trim().toLowerCase();
  const filtered = useMemo(
    () =>
      products.filter((p) => {
        const matchCat = activeCategory === ALL_CATEGORIES || p.category === activeCategory;
        const matchSearch =
          !searchTerm ||
          [p.name, p.sku, p.barcode, p.category]
            .filter((value): value is string => Boolean(value))
            .some((value) => value.toLowerCase().includes(searchTerm));
        return matchCat && matchSearch;
      }),
    [products, activeCategory, searchTerm]
  );

  const addProduct = useCallback(
    (product: Product) => {
      if (product.isActive === false || isOutOfStockProduct(product)) return;

      try {
        addItem(buildMenuItemCartProduct(product));
      } catch (error) {
        toast.error(
          error instanceof Error
            ? error.message
            : t(
                isRetail
                  ? "pos.products.addProductFailed"
                  : "pos.products.addItemFailed",
              ),
        );
      }
    },
    [addItem, isRetail, t]
  );

  return (
    <div className="flex-1 flex flex-col overflow-hidden">
      {/* Toolbar */}
      <div className="p-3 border-b border-pos-border space-y-2 shrink-0">
        <input
          className="w-full rounded-lg bg-white/6 border border-pos-border px-3.5 py-2 text-sm text-pos-text placeholder:text-pos-muted outline-none focus:border-white/20 transition-colors"
          type="search"
          placeholder={t(
            isRetail ? "pos.products.searchProducts" : "pos.products.searchItems",
          )}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
        <div className="flex gap-1.5 overflow-x-auto pb-0.5 scrollbar-none">
          {allCategories.map((cat) => (
            <button
              key={cat}
              className={`shrink-0 px-3 py-1.5 rounded-full text-xs font-semibold transition-colors ${
                activeCategory === cat
                  ? "bg-pos-text text-pos-bg"
                  : "bg-white/6 text-pos-muted hover:bg-white/10"
              }`}
              onClick={() => setActiveCategory(cat)}
            >
              {cat === ALL_CATEGORIES ? t("pos.products.all") : cat}
            </button>
          ))}
        </div>
      </div>

      {/* Grid */}
      <div className="flex-1 overflow-y-auto p-3">
        {filtered.length === 0 ? (
          <div className="flex items-center justify-center h-40 text-pos-muted text-sm">
            {t(isRetail ? "pos.products.noProducts" : "pos.products.noItems")}
          </div>
        ) : (
          <div className="grid grid-cols-3 gap-2.5">
            {filtered.map((product) => (
              <ProductTile
                key={product.id}
                product={product}
                imageUrl={cdnImageUrl(product.imageUrl)}
                inventoryEnabled={inventoryEnabled}
                currency={currency}
                onAdd={addProduct}
              />
            ))}
          </div>
        )}
      </div>
    </div>
  );
};

export default ProductGrid;
