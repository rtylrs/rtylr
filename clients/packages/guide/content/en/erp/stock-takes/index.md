---
title: Stock counts
summary: Count the stock physically present in one warehouse.
sections:
  - scope
  - count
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

Creating a count and completing it require different permissions. Check the warehouse and the products listed before counting. The figures you enter stay on this page until you complete the count.
