---
title: Busy periods
summary: Extra time applies only to linked orders with a preparation time.
sources:
  - clients/app/src/modules/pager/routes.tsx
  - clients/app/src/modules/pager/shared/components/RenniliStaffGate.tsx
  - clients/app/src/modules/pager/shared/lib/clients.ts
  - clients/app/src/modules/pager/shared/lib/pagerClients.tsx
  - clients/app/src/modules/pager/screens/Staff/Board.tsx
  - clients/app/src/modules/pager/screens/Staff/BoardOrders.tsx
  - clients/app/src/modules/pager/screens/Staff/Display.tsx
  - clients/app/src/modules/pager/screens/Public/Ticket.tsx
  - clients/app/src/modules/pager/screens/Public/Scan.tsx
  - clients/app/src/modules/pager/shared/lib/orderSteps.ts
  - clients/app/src/modules/pager/shared/lib/ringtones.ts
  - clients/app/src/modules/pager/screens/Public/Try.tsx
  - clients/app/src/modules/pager/screens/Staff/orderSteps.ts
  - clients/app/src/modules/pager/shared/lib/ticketNumber.ts
  - clients/app/src/modules/pager/shared/components/OrderProgress.tsx
  - services/onion/contexts/pos-orders/src/infrastructure.rs
  - clients/app/src/modules/pager/shared/lib/usePagerVenue.ts
  - clients/app/src/modules/pager/pagerPaths.ts
  - services/onion/contexts/pager/src/api.rs
  - services/onion/contexts/pager/src/domain.rs
  - services/onion/contexts/pager/src/application.rs
  - services/onion/contexts/pager/src/infrastructure.rs
  - services/onion/contexts/pager/src/domain/ticket.rs
  - services/onion/contexts/pager/src/application/orders.rs
  - services/onion/contexts/pager/src/domain/orders.rs
  - services/onion/contexts/pager/src/domain/stats.rs
---

Extra time applies only to linked orders with a preparation time. Customers who scan the code with their phones get no extra time. Choose how many minutes to add and how long the increase should last. For example, adding 10 minutes for 30 minutes extends new estimates during the next half hour. Switching it on leaves existing estimates in place, but accepting a pending order can recalculate its estimate.
