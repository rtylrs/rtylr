---
title: Choosing the warehouse
summary: Check the warehouse before creating the count.
sources:
  - services/onion/contexts/erp-inventory/src/infrastructure.rs
  - services/onion/internal/modules/erp/sql/schema/erp/stock_takes.sql
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/batch.rs
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/adjustment.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/stock-takes/StockTakes.tsx
  - clients/app/src/modules/erp/features/stock-takes/useStockTakes.ts
  - clients/app/src/modules/erp/features/stock-takes/stockTakeUtils.ts
  - clients/app/src/modules/erp/features/inventory/useInventory.ts
  - services/onion/contexts/erp-stock-takes/src/api.rs
  - services/onion/contexts/erp-stock-takes/src/application.rs
  - services/onion/contexts/erp-stock-takes/src/infrastructure.rs
---

The inventory report supplies active products with tracking enabled. Expected quantities come from the chosen warehouse when you create the count. Missing or negative quantities become zero. Exclude stock at other locations and stock without a warehouse.
