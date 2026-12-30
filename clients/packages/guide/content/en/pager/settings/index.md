---
title: Venue settings
summary: Review how customers join and receive alerts.
sections:
  - enabled
  - labels
  - prep
  - sound
  - numbers
  - menu
  - capacity
  - review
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

Check the venue’s settings before the next shift. Changes to switches and selections are sent as you make them. The review link has its own save action. If the settings are read only, ask someone with permission to update them.
