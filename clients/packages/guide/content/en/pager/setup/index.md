---
title: Setting up Rennili
summary: Check the business phone and the address before activation.
sections:
  - phone
  - slug
sources:
  - clients/app/src/modules/pager/routes.tsx
  - clients/app/src/modules/pager/shared/components/RenniliStaffGate.tsx
  - clients/app/src/modules/pager/shared/lib/clients.ts
  - clients/app/src/modules/pager/shared/lib/pagerClients.tsx
  - clients/app/src/modules/pager/screens/Staff/Setup.tsx
  - clients/app/src/modules/pager/shared/lib/usePagerVenue.ts
  - clients/app/src/modules/pager/pagerPaths.ts
  - clients/app/src/modules/pager/shared/lib/claimPager.ts
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-admin/src/config/repo.rs
  - services/onion/contexts/hub-business/src/api.rs
  - services/onion/contexts/pager/src/api.rs
  - services/onion/contexts/pager/src/domain.rs
  - services/onion/contexts/pager/src/application.rs
  - services/onion/contexts/pager/src/infrastructure.rs
  - services/onion/contexts/pager/src/domain/ticket.rs
  - services/onion/contexts/pager/src/application/orders.rs
  - services/onion/contexts/pager/src/domain/orders.rs
  - services/onion/contexts/pager/src/domain/stats.rs
---

Setup saves the phone on the business first, sets an address if one is missing and then turns on the pager. If a later step fails, the phone may already have changed. Check the details before trying again.
