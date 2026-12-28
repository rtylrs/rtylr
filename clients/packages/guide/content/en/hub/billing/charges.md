---
title: Current charges
summary: Read the seat and paid add-on amounts separately.
sources:
  - clients/app/src/features/billing/Billing.tsx
  - clients/app/src/shared/hooks/queries/useSubscription.ts
  - services/onion/contexts/organization-subscriptions/src/api.rs
  - services/onion/contexts/organization-subscriptions/src/application.rs
  - services/onion/contexts/organization-subscriptions/src/infrastructure.rs
---

When charges are listed, check the seat line for counts and rates or a grant in place of those amounts. Active paid add-ons appear separately. If a grant is shown, check which charge it covers. Use this breakdown to understand the current estimate before comparing it with billing history.
