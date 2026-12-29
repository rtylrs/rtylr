---
title: Receiving a transfer
summary: Recording receipt moves the whole shipment immediately.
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

You can receive a draft or a transfer in transit. Receipt subtracts stock from the source warehouse and adds it to the destination. It fails if the source would go below zero. If only part arrived, do not confirm the full transfer.
