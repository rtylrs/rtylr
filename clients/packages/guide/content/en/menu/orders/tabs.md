---
title: Order status filters
summary: Counts and filters cover the current page of up to 50 orders.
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

Counts and filters cover the current page of up to 50 orders. Changing tabs returns you to page one. An empty tab can have matches on another page. Pending shows new pending orders. In Progress includes confirmed, preparing, ready, served and held orders. Completed includes paid, completed, cancelled, refunded and voided orders.
