---
title: Earning points
summary: This is the number of points per dollar spent.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/loyalty/Loyalty.tsx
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

The controls let you select from one to ten points per dollar. A value of two would represent two points for each dollar. This is different from what those points are worth when redeemed. Saving currently fails, so check the stored rate after reloading.
