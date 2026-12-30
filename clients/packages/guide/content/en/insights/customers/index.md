---
title: Customer activity
summary: Compare customer records with purchases at the till.
sections:
  - lifetime
  - churn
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

The total counts customer records. The top customers list ranks buyers by what they spent on paid till orders in the period. A customer can have a record without appearing on that list. The new customer count uses the report period, which can cross a month boundary.
