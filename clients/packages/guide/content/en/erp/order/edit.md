---
title: Editing draft lines
summary: Saving replaces the draft’s full list of lines.
sources:
  - clients/app/src/modules/erp/shared/lib/draftLines.ts
  - clients/app/src/modules/erp/shared/hooks/useDraftLines.ts
  - services/onion/contexts/erp-purchases/src/domain.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderDetail.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderLinesEditor.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderLineFields.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderHistory.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderActions.tsx
  - clients/app/src/modules/erp/features/purchasing/usePurchaseOrders.ts
  - services/onion/contexts/erp-purchases/src/api.rs
  - services/onion/contexts/erp-purchases/src/application.rs
  - services/onion/contexts/erp-purchases/src/infrastructure.rs
---

Keep every line you still need. Each one needs a product, a quantity of at least 0.001 and a nonnegative unit cost. The limit is 500 lines. If you leave costs blank, saving stops. Choose “Use 0 for blank costs” only if all those costs are zero, then save again. You cannot approve an order you created or one whose lines you last edited.
