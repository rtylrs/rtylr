---
title: Preparing a transfer
summary: Choose two different warehouses and include at least one product.
sources:
  - clients/app/src/modules/erp/shared/lib/draftLines.ts
  - clients/app/src/modules/erp/shared/hooks/useDraftLines.ts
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

The source is where the stock leaves. The destination is where it arrives. For each line you start, choose a product and enter a quantity above zero. Complete or remove unfinished lines before saving. The quantities of repeated products are combined when received.
