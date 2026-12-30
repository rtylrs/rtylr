---
title: Customers who stopped buying
summary: Churn counts previous buyers who had no paid till order in the period.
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

The churn section uses each buyer’s last paid order up to the end of the period. The cards above apply buyer percentages to the total number of customer records and round the result. This can give different counts when some customers have never bought anything.
