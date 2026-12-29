---
title: Compare billing periods
summary: Compare monthly and yearly prices for suites.
sources:
  - clients/app/src/features/billing/Billing.tsx
  - clients/app/src/shared/hooks/queries/useSubscription.ts
  - services/onion/contexts/organization-subscriptions/src/api.rs
  - services/onion/contexts/organization-subscriptions/src/application.rs
  - services/onion/contexts/organization-subscriptions/src/infrastructure.rs
---

Single app plans always display monthly prices. The switch affects only the suite comparison and is disabled during a trial. Changing the display leaves your subscription unchanged.
