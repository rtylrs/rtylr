---
title: Loyalty members
summary: Search checks the names of members already loaded.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/loyalty/LoyaltyMembers.tsx
  - clients/app/src/modules/crm/shared/hooks/queries/useLoyalty.ts
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - clients/app/src/modules/crm/shared/schemas/loyalty.ts
  - services/onion/contexts/crm-customers/src/api.rs
  - services/onion/contexts/crm-customers/src/api/tiers.rs
  - services/onion/contexts/crm-customers/src/api/rewards.rs
  - services/onion/contexts/crm-customers/src/application.rs
  - services/onion/contexts/crm-customers/src/domain.rs
  - services/onion/contexts/crm-customers/src/infrastructure.rs
  - services/onion/contexts/crm-customers/src/infrastructure/loyalty.rs
---

The list includes active customers with points or recorded visits, so a member can have a zero balance. It loads up to 100 records at a time, starting with the highest point balances. Clear the search and load more members before concluding that a customer is missing.
