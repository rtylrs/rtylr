---
title: Matching a phone
summary: Use the code on the customer’s phone to select the right ticket.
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

When customers scan without entering their own number, match the code on the phone with the code on the board. Add a name or order number according to the venue settings. Check the match before saving so the right phone receives the alert.
