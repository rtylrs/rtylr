---
title: Product details
summary: Compare the sale price, cost and stock before making changes.
sections:
  - delete
  - adjust
  - matrix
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

Margin is the difference between sale price and cost as a percentage of the sale price. The barcode image is a layout preview. Its bars cannot be scanned at checkout. The activity panel always shows an empty message, even if stock has changed.
