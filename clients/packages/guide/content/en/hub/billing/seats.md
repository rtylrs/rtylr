---
title: Included and billable seats
summary: Every plan includes the first 10 active seats.
sources:
  - clients/app/src/features/billing/Billing.tsx
  - clients/app/src/shared/hooks/queries/useSubscription.ts
  - services/onion/contexts/organization-subscriptions/src/api.rs
  - services/onion/contexts/organization-subscriptions/src/application.rs
  - services/onion/contexts/organization-subscriptions/src/infrastructure.rs
  - services/onion/contexts/organization-subscriptions/src/domain.rs
---

Every plan includes the first 10 active seats. Additional seats are billable unless a grant covers them. A grant covering all seats brings the billable count to zero. Check current charges to see how the grant applies.
