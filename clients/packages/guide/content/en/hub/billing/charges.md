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

Seat charges are prorated by day, so the amount grows as you use billable seats during the month. A change in seat count can create separate lines for one month. Paid add-ons appear separately. If you see a grant, check which charges it covers.
