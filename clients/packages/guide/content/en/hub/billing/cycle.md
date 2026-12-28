---
title: Compare billing periods
summary: Switch the comparison between monthly and yearly prices.
sources:
  - clients/app/src/features/billing/Billing.tsx
  - clients/app/src/shared/hooks/queries/useSubscription.ts
  - services/onion/contexts/organization-subscriptions/src/api.rs
  - services/onion/contexts/organization-subscriptions/src/application.rs
  - services/onion/contexts/organization-subscriptions/src/infrastructure.rs
---

Use the monthly and yearly options to compare plan prices for the seat count shown. During a trial the switch is disabled. The comparison uses the current included seat allowance to work out how many seats are billable. Switching the display does not change your current subscription.
