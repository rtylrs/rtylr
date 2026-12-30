---
title: Printing the counter poster
summary: Check the venue and QR code before printing.
sources:
  - clients/app/src/modules/pager/routes.tsx
  - clients/app/src/modules/pager/shared/components/RenniliStaffGate.tsx
  - clients/app/src/modules/pager/shared/lib/clients.ts
  - clients/app/src/modules/pager/shared/lib/pagerClients.tsx
  - clients/app/src/modules/pager/screens/Staff/Poster.tsx
  - clients/app/src/modules/pager/screens/Staff/CounterPoster.tsx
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

The poster uses the venue link to bring customers to the pager on their own phones. Print a copy and check the code before putting it on the counter. If the venue link is missing, printing stays unavailable until there is a link.
