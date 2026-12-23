import React from "react";
import { cdnImageUrl } from "@voxire/config";
import { useTranslation } from "react-i18next";
import type { MenuItem } from "@voxire/voxie/pos/menu_item/v1/types";
import { formatCurrency } from "../utils/format";
import { stockBadge } from "../utils/stockBadge";

interface ItemTileProps {
  item: MenuItem;
  onClick: (item: MenuItem) => void;
  size?: "sm" | "md" | "lg";
  disabled?: boolean;
}

// Memoized grid tile: catalog screens re-render on search/category changes
// and every tile carries an <img>, so identity-stable props matter here.
const ItemTile = React.memo<ItemTileProps>(function ItemTile({
  item,
  onClick,
  size = "md",
  disabled,
}) {
  const { t } = useTranslation();
  const stock = item.stock;
  const isOutOfStock =
    item.trackInventory === true &&
    item.allowBackorder !== true &&
    typeof stock === "number" &&
    Number.isFinite(stock) &&
    stock <= 0;
  const unavailable = disabled || item.isActive === false || isOutOfStock;
  const showStock =
    item.trackInventory !== false && typeof stock === "number" && Number.isFinite(stock);
  const badge = showStock ? stockBadge(stock) : null;
  const padding =
    size === "lg"
      ? "p-4 min-h-[7rem]"
      : size === "sm"
        ? "p-2 min-h-[4rem]"
        : "p-3 min-h-[5.5rem]";
  const imageUrl = cdnImageUrl(item.imageUrl);
  return (
    <button
      onClick={() => !unavailable && onClick(item)}
      disabled={unavailable}
      className={`text-start ${padding} rounded-xl bg-pos-card border border-pos-border hover:border-white/25 transition active:scale-[0.97] flex flex-col justify-between ${
        unavailable ? "opacity-50 cursor-not-allowed" : ""
      }`}
    >
      {imageUrl ? (
        <img
          src={imageUrl}
          alt={item.name}
          loading="lazy"
          className="w-full aspect-square object-contain rounded-lg bg-white p-2 mb-1.5"
        />
      ) : (
        <div className="mb-1.5 flex w-full aspect-square items-center justify-center rounded-lg bg-white/6 text-sm font-semibold text-pos-muted">
          {(item.name ?? '').slice(0, 1).toUpperCase()}
        </div>
      )}
      <div className="flex-1">
        <p className="text-sm font-semibold text-pos-text leading-tight line-clamp-2">
          {item.name}
        </p>
        {item.sku && (
          <p className="mt-1 truncate text-[10px] font-medium uppercase tracking-wide text-pos-muted/80">
            {item.sku}
          </p>
        )}
        <p className="text-xs text-pos-muted mt-1">
          {formatCurrency(item.salePrice ?? 0)}
        </p>
        {badge && (
          <p className="mt-1 text-[10px] font-semibold text-pos-muted">
            {badge.key === "oversold"
              ? t("shared.itemTile.oversold", { stock: badge.stock })
              : t("shared.itemTile.inStock", { stock: badge.stock })}
          </p>
        )}
      </div>
      {unavailable && (
        <span className="text-[10px] text-destructive font-semibold mt-1">
          {t("shared.itemTile.outOfStock")}
        </span>
      )}
    </button>
  );
});

export default ItemTile;
