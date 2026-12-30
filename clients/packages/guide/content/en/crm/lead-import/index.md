---
title: Import sales leads
summary: Use a text file with a header row and up to 200,000 data rows.
sections:
  - mapping
  - duplicates
  - defaults
  - submit
  - stop
  - undo
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/sales/data/queries.ts
  - clients/app/src/modules/crm/features/sales/data/model.ts
  - clients/app/src/modules/crm/features/sales/LeadImport.tsx
  - clients/app/src/modules/crm/features/sales/data/leadImport.ts
  - clients/app/src/modules/crm/features/sales/data/leadFilters.ts
  - services/onion/contexts/crm-sales/src/api.rs
  - services/onion/contexts/crm-sales/src/application.rs
  - services/onion/contexts/crm-sales/src/domain.rs
  - services/onion/contexts/crm-sales/src/infrastructure.rs
  - services/onion/contexts/crm-sales/src/api/imports.rs
  - services/onion/contexts/crm-sales/src/infrastructure/search.rs
  - services/onion/contexts/crm-sales/src/infrastructure/imports.rs
  - services/onion/contexts/crm-sales/src/domain/phone.rs
---

Export spreadsheets to CSV before selecting a file. Check the recent imports first if you are retrying a file. The list shows the latest 20 imports. Clear the search and other filters before selecting an import. They can hide leads linked to it.
