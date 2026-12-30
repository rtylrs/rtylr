---
title: Handle matching leads
summary: Skip leaves matches alone. Filling missing details changes existing records.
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

Filling a missing amount on a match leaves the existing billing period unchanged. Check both together. The import looks for an email match first, then a phone match, then a company and person match. It also checks earlier rows in the file. Filling missing details can add a phone number, notes or an estimated value. The updated count can include matches with no gaps to fill. Undo does not reverse these edits.
