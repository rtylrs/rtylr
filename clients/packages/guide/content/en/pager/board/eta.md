---
title: Changing one estimate
summary: Adjust the time remaining for a waiting ticket.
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

A ticket without a linked order closes one hour after check-in, even if the estimate is longer. A ticket with a linked order closes after six hours. For a labeled ticket or an accepted order in preparation, use the short adjustments to change the remaining time. Pending orders must be accepted first. A custom value sets the number of minutes from now, between 1 and 120. The customer can see the revised estimate. This changes one ticket and leaves the venue’s usual preparation time alone.
