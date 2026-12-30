---
title: Orders
summary: Open an order to see the customer’s name, items and totals.
sections:
  - tabs
  - totals
  - advance
  - cancel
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
  - services/onion/contexts/pos-orders/src/api/legacy.rs
---

An order’s status describes where it is in the order process. It does not always tell you whether the customer paid. Refresh before acting, especially when another teammate may be handling the same order.
