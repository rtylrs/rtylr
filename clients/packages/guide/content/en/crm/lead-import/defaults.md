---
title: Set import defaults
summary: Check who will receive new leads and how their values are measured.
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

The selected representative applies to new leads. The default source starts as the file name without its extension. It fills rows without a source. Choose whether the amount is a one-time, monthly or yearly value. Split files that mix billing periods before importing. When filling a matched lead’s missing value, the importer copies the amount but keeps the existing billing period. Check the period on the lead.
