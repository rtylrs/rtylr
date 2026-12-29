---
title: Stock transfers
summary: Use a transfer to move products between warehouses.
sections:
  - draft
  - receive
sources:
  - services/onion/contexts/erp-stock-transfers/src/domain.rs
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/batch.rs
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/adjustment.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/stock-transfers/StockTransfers.tsx
  - clients/app/src/modules/erp/features/stock-transfers/stockTransferSchema.ts
  - clients/app/src/modules/erp/features/stock-transfers/useStockTransfers.ts
  - services/onion/contexts/erp-stock-transfers/src/api.rs
  - services/onion/contexts/erp-stock-transfers/src/application.rs
  - services/onion/contexts/erp-stock-transfers/src/infrastructure.rs
---

A draft records the planned move. The list shows a line count. Check the source, destination and quantities against the shipment before receiving it. Creating the draft leaves the stock in the source warehouse.
