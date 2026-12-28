---
title: Included and billable seats
summary: Separate the seats covered by your plan from those above its allowance.
sources:
  - clients/app/src/features/billing/Billing.tsx
  - clients/app/src/shared/hooks/queries/useSubscription.ts
  - services/onion/contexts/organization-subscriptions/src/api.rs
  - services/onion/contexts/organization-subscriptions/src/application.rs
  - services/onion/contexts/organization-subscriptions/src/infrastructure.rs
---

Check the active seat count against the number included in your plan. Seats up to the included limit count as included. For a grant covering all seats, none are billable. Otherwise the remainder are billable seats. Use the current charges section to see the amounts applied, including any grant shown there.
