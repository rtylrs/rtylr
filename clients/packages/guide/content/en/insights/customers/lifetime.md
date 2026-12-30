---
title: Customer lifetime value
summary: See how many customers fall into each spending range.
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/customers/Customers.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsCustomers.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/api/customer.rs
  - services/onion/contexts/insights/src/infrastructure/customer.rs
---

Each range groups customers by the total of their paid till orders over time. The lowest range can also include customer records with no purchases. These counts describe past spending and do not predict what customers will spend next.
