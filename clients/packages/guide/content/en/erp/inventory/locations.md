---
title: Stock by location
summary: Check which location holds the units you need.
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

The breakdown can include warehouses, point of sale branches and stock outside any warehouse. Do not include unassigned stock when counting one warehouse. If the breakdown fails to load, check again before relying on the total for a specific location.
