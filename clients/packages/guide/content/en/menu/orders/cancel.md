---
title: Cancelling an order
summary: You cannot cancel a fully or partially paid order here. Check the payment at the till.
sources:
  - services/onion/contexts/pos-orders/src/domain/settlement.rs
  - services/onion/contexts/pos-orders/src/infrastructure/settlement.rs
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

You cannot cancel a fully or partially paid order here. Check the payment at the till. You need permission to edit menus or permission to create orders with access to a POS scope. You can cancel a pending, confirmed, preparing or ready order. If its status has changed when checked, review the updated order before deciding what to do. Coordinate with teammates. A status change after that check can still be overwritten. Check payment and stock separately because this action does not refund the customer or restore stock.
