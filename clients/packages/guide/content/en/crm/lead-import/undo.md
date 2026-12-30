---
title: Undo a lead import
summary: Undo can permanently delete new leads, even after you edit their details.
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

Undo removes leads created by this import that still have new status and no recorded last activity, next follow-up or linked deal. Changing a phone number alone does not protect a lead. Clear other filters and the search first. Undo can also delete leads hidden from the list. Changes made to pre-existing leads remain.
