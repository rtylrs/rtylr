---
title: Skipping duplicate emails
summary: The duplicate check uses email addresses, not phone numbers.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/customers/ImportCustomers.tsx
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - clients/app/src/modules/crm/shared/hooks/queries/useCustomers.ts
  - services/onion/contexts/crm-customers/src/api.rs
  - services/onion/contexts/crm-customers/src/application.rs
  - services/onion/contexts/crm-customers/src/infrastructure.rs
---

With duplicate checking on, a nonempty email address already stored for this business causes the row to be skipped. A matching name or phone number alone will not stop the import. Skipped duplicates count as neither imported nor failed.
