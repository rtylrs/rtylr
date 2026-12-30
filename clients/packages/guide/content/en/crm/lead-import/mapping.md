---
title: Match columns to lead fields
summary: Each row needs a company name or a person’s name.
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

Check the decimal separator. The importer reads 1.200 as 1.20, not 1200. Check the suggested mapping against the first three rows. Map a full name or separate first and last names. If either separate name has a value, the full name is ignored for that row. Check values carefully. An unreadable amount can be left out without rejecting the row.
