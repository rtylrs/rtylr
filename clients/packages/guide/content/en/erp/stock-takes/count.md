---
title: Completing the count
summary: Completion sets the warehouse stock to the quantities you enter.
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

Enter a count for every product, including zero where there is none. Use up to three decimal places. Variance adds up the differences from expected quantities. Shortages can cancel out surpluses, so check every line. Completion can overwrite more recent stock changes. A completed count cannot be reopened.
