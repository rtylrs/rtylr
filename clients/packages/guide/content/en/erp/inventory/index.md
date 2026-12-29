---
title: Inventory
summary: Compare current stock with the low stock threshold for each product.
sections:
  - locations
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/inventory/Inventory.tsx
  - clients/app/src/modules/erp/features/inventory/StockLocationBreakdown.tsx
  - clients/app/src/modules/erp/features/inventory/useInventory.ts
  - clients/app/src/modules/erp/features/products/useProducts.ts
  - services/onion/contexts/erp-inventory/src/api.rs
  - services/onion/contexts/erp-inventory/src/application.rs
  - services/onion/contexts/erp-inventory/src/infrastructure.rs
---

The low stock column shows the threshold. At a positive threshold the status already shows Low Stock even though the quantity keeps its normal color. The quantity changes color below that threshold. Check the location breakdown before moving stock.
