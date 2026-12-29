---
title: Importing customer records
summary: Use a CSV with a header row and up to 1,000 customer rows.
sections:
  - mapping
  - duplicates
  - submit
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

Put customer names, email addresses and phone numbers in separate columns. Use one row per customer and check the preview before importing. The preview shows up to ten rows, but importing submits all data rows. This form does not import consent preferences from the file.
