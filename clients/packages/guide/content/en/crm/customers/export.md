---
title: Exporting customer rows
summary: The CSV contains the filtered rows already loaded, regardless of selection.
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

Check the search and tier filter before downloading. The file includes matching customers already loaded into the list, including rows outside the visible part of the screen. Checking individual boxes does not limit the export to those people. For a single customer’s data, open that profile instead.
