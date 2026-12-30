---
title: Accepting new scans
summary: This switch affects customers using the venue link.
sources:
  - clients/app/src/modules/pager/routes.tsx
  - clients/app/src/modules/pager/shared/components/RenniliStaffGate.tsx
  - clients/app/src/modules/pager/shared/lib/clients.ts
  - clients/app/src/modules/pager/shared/lib/pagerClients.tsx
  - clients/app/src/modules/pager/screens/Staff/Board.tsx
  - clients/app/src/modules/pager/screens/Staff/BoardOrders.tsx
  - clients/app/src/modules/pager/screens/Public/Ticket.tsx
  - clients/app/src/modules/pager/screens/Public/Scan.tsx
  - clients/app/src/modules/pager/shared/lib/orderSteps.ts
  - clients/app/src/modules/pager/shared/lib/ringtones.ts
  - clients/app/src/modules/pager/screens/Public/Try.tsx
  - clients/app/src/modules/pager/screens/Staff/orderSteps.ts
  - clients/app/src/modules/pager/shared/lib/ticketNumber.ts
  - clients/app/src/modules/pager/shared/components/OrderProgress.tsx
  - services/onion/contexts/pos-orders/src/infrastructure.rs
  - services/onion/contexts/pager/src/api.rs
  - services/onion/contexts/pager/src/domain.rs
  - services/onion/contexts/pager/src/application.rs
  - services/onion/contexts/pager/src/infrastructure.rs
  - services/onion/contexts/pager/src/domain/ticket.rs
  - services/onion/contexts/pager/src/application/orders.rs
  - services/onion/contexts/pager/src/domain/orders.rs
  - services/onion/contexts/pager/src/domain/stats.rs
---

Turn the pager on before displaying the QR code. Before turning it off, check who is still waiting. Customers will be unable to open or refresh existing tickets or acknowledge alerts. Turning it off also blocks new scans and new tickets from linked orders.
