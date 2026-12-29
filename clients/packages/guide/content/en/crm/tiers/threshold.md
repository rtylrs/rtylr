---
title: Minimum points
summary: Keep the new threshold strictly between neighboring tiers.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/loyalty/LoyaltyTiers.tsx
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

This minimum describes the displayed tier. Points adjustments use separate program settings to calculate the customer’s actual tier. A starting tier can begin at zero. The editor checks that each threshold is higher than the one before it and lower than the next one. Passing this check does not mean the change was saved.
