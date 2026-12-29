---
title: Creating a reward
summary: The form starts at 100 points and ten available rewards.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/loyalty/LoyaltyRewards.tsx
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

Enter a whole number of at least one point and a stock quantity of zero or more. Zero stock is different from unlimited stock. The form creates an active reward. If you leave the category blank, the reward goes into the general category.
