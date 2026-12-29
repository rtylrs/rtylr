---
title: Customer list
summary: A tier filter narrows the records already loaded.
sections:
  - export
  - tags
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/customers/Customers.tsx
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - clients/app/src/modules/crm/shared/hooks/queries/useCustomers.ts
  - services/onion/contexts/crm-customers/src/api.rs
  - services/onion/contexts/crm-customers/src/application.rs
  - services/onion/contexts/crm-customers/src/infrastructure.rs
---

Search for a customer before filtering by loyalty tier. The list loads customers in batches of 100. The tier filter applies to the customers loaded so far, so the first matches may not represent the entire business. The loaded count is shown before tier filtering.
