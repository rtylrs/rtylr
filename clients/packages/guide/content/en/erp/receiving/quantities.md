---
title: Received quantities
summary: Enter the total received so far for each line, including earlier deliveries.
sources:
  - services/onion/contexts/erp-purchases/src/domain.rs
  - clients/app/src/modules/erp/shared/lib/initialWarehouse.ts
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/adjustment.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/purchasing/Receiving.tsx
  - clients/app/src/modules/erp/features/purchasing/usePurchaseOrders.ts
  - services/onion/contexts/erp-purchases/src/api.rs
  - services/onion/contexts/erp-purchases/src/application.rs
  - services/onion/contexts/erp-purchases/src/infrastructure.rs
---

If you already received three units and two more arrive, set the total to five. A recorded zero stays zero. If the response omits the amount, the form can show the full order quantity. The controls change the total by one between the previous and ordered quantities. If you cannot select the exact amount, do not confirm.
