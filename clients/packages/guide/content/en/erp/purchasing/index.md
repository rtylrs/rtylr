---
title: Purchase orders
summary: Review orders by status before sending, approving or receiving stock.
sections:
  - draft
sources:
  - services/onion/contexts/erp-purchases/src/domain.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/purchasing/Purchasing.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderLineFields.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderActions.tsx
  - clients/app/src/modules/erp/features/purchasing/usePurchaseOrders.ts
  - services/onion/contexts/erp-purchases/src/api.rs
  - services/onion/contexts/erp-purchases/src/application.rs
  - services/onion/contexts/erp-purchases/src/infrastructure.rs
---

Export includes all pages matching the selected status. Printing needs the order details. Send changes a draft to sent without emailing the supplier. Approval is a separate decision. Open the order to check its lines and history.
