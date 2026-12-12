import React from "react";
import { AlertTriangle, ShoppingBag } from "lucide-react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import ScreenLayout from "../../layouts/ScreenLayout";
import EmptyState from "../../shared/components/EmptyState";
import Skeleton from "../../shared/components/Skeleton";
import { useCombos } from "./useCombos";
import { useCartStore } from "../../shared/stores/cartStore";
import { formatCurrency } from "../../shared/utils/format";
import {
  buildComboCartProduct,
  COMBO_CART_ERROR,
} from "../../shared/utils/cart/cartProduct";

const CombosScreen: React.FC = () => {
  const { t } = useTranslation();
  const { combos, loading, error } = useCombos();
  const addItem = useCartStore((s) => s.addItem);

  const addCombo = (combo: (typeof combos)[number]) => {
    try {
      const product = buildComboCartProduct(combo);
      // The cart line key has no product-kind field. Use the otherwise-unused
      // variant slot to keep a combo distinct from a menu item with the same ID.
      addItem({ ...product, variantName: "combo" });
    } catch (error) {
      if (error instanceof Error && error.message === COMBO_CART_ERROR) {
        toast.error(t("combos.invalidCombo"));
      } else {
        toast.error(
          error instanceof Error ? error.message : t("combos.addFailed"),
        );
      }
      return;
    }
    toast.success(t("combos.added", { name: combo.name }));
  };

  return (
    <ScreenLayout title={t("combos.title")} subtitle={t("combos.subtitle")}>
      <div className="p-5">
        {loading ? (
          <Skeleton rows={6} />
        ) : error ? (
          <EmptyState
            icon={AlertTriangle}
            title={t("combos.loadFailed")}
            message={error}
          />
        ) : combos.length === 0 ? (
          <EmptyState
            icon={ShoppingBag}
            title={t("combos.empty")}
            message={t("combos.emptyHint")}
          />
        ) : (
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
            {combos.map((c) => (
              <div
                key={c.id}
                className="rounded-xl bg-pos-card border border-pos-border p-4 flex flex-col gap-3"
              >
                <div>
                  <h3 className="text-base font-bold text-pos-text">
                    {c.name}
                  </h3>
                  {c.description && (
                    <p className="text-xs text-pos-muted mt-1">
                      {c.description}
                    </p>
                  )}
                  <p className="text-lg font-bold text-pos-text mt-2">
                    {formatCurrency(c.price)}
                  </p>
                </div>
                <div className="space-y-1">
                  {c.items.map((it, idx) => (
                    <div key={idx} className="text-xs text-pos-muted">
                      {it.qty}× {it.name ?? it.itemId}
                    </div>
                  ))}
                </div>
                <button
                  onClick={() => addCombo(c)}
                  className="mt-auto h-11 rounded-lg bg-pos-text text-pos-bg font-bold text-sm hover:opacity-90 transition"
                >
                  {t("combos.addToOrder")}
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </ScreenLayout>
  );
};

export default CombosScreen;
