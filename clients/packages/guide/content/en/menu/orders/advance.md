---
title: Moving an order forward
summary: Each action changes the shared order status immediately.
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/orders/Orders.tsx
  - clients/app/src/shared/utils/canAccessPortalPath.ts
  - clients/app/src/shared/hooks/queries/useOrders.ts
  - clients/app/src/shared/schemas/orders.ts
  - services/onion/contexts/pos-orders/src/api.rs
  - services/onion/contexts/pos-orders/src/domain.rs
  - services/onion/contexts/pos-orders/src/application.rs
  - services/onion/contexts/pos-orders/src/infrastructure.rs
  - services/onion/contexts/pos-orders/src/infrastructure/history.rs
---

Each action changes the shared order status immediately. Viewing orders alone is not enough. You need permission to edit menus or permission to create orders with access to a POS scope. Confirm a pending order, start preparation, mark it ready and then mark it served as each step happens. Close the details, refresh and reopen the order first. Coordinate with teammates. Even after you refresh, your action can overwrite a newer status. Marking an order served does not collect payment.
