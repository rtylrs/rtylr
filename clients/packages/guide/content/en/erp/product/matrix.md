---
title: Preparing variants
summary: Check each combination before creating the variants.
sources:
  - services/onion/contexts/erp-products/src/api/writes.rs
  - services/onion/contexts/erp-products/src/infrastructure/writes.rs
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/batch.rs
  - services/onion/contexts/erp-variants/src/api.rs
  - services/onion/contexts/erp-inventory/src/api.rs
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/adjustment.rs
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/pos.rs
  - services/onion/contexts/erp-recipes/src/domain.rs
  - services/onion/contexts/erp-recipes/src/application.rs
  - services/onion/contexts/erp-variants/src/infrastructure.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/products/ProductDetail.tsx
  - clients/app/src/modules/erp/features/products/useProducts.ts
  - clients/app/src/modules/erp/shared/components/QuickStockAdjust.tsx
  - clients/app/src/modules/erp/features/inventory/useInventory.ts
  - clients/app/src/modules/erp/shared/components/BarcodeSvg.tsx
  - clients/app/src/modules/erp/features/products/components/RecipeCard.tsx
  - clients/app/src/modules/erp/features/products/components/VariantMatrix.tsx
  - clients/app/src/modules/erp/features/products/useVariants.ts
  - services/onion/contexts/erp-products/src/api.rs
  - services/onion/contexts/erp-products/src/application.rs
  - services/onion/contexts/erp-products/src/infrastructure.rs
---

Add options such as size and color, then generate the preview. Check the SKU, price and stock on each line. Variants are created one at a time. If creation stops, earlier variants stay saved. Review the remaining lines before trying again. Deleting a saved variant removes that version. Creating, editing and deleting variants each require the corresponding product permission.
