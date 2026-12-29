---
title: Redemption rate
summary: This figure estimates how many points equal one dollar.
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

For a positive rate, the display divides one dollar by the configured value per point and rounds to a whole number. For example, a value of one cent per point gives 100 points per dollar. This is a readout. The earning controls above it do not change the redemption rate.
