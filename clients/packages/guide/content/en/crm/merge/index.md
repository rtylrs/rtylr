---
title: Merging duplicate customers
summary: Use this only for two profiles of the same person.
sections:
  - primary
  - confirm
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/customers/MergeCustomers.tsx
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - clients/app/src/modules/crm/shared/hooks/queries/useCustomers.ts
  - services/onion/contexts/crm-customers/src/api.rs
  - services/onion/contexts/crm-customers/src/application.rs
  - services/onion/contexts/crm-customers/src/infrastructure.rs
---

Check names and contact information before choosing two customers. The pickers request up to 100 customers. If a profile is missing, check the full customer list first. The preview shows combined totals. Do not merge unless you can see both names and the preview.
