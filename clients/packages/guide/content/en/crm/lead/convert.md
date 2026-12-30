---
title: Qualify a lead
summary: If you convert without a deal, you cannot undo qualification.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/sales/data/queries.ts
  - clients/app/src/modules/crm/features/sales/data/model.ts
  - clients/app/src/modules/crm/features/sales/LeadDetail.tsx
  - clients/app/src/modules/crm/features/sales/components/LeadModals.tsx
  - clients/app/src/modules/crm/features/sales/components/LeadFormModal.tsx
  - services/onion/contexts/crm-sales/src/api.rs
  - services/onion/contexts/crm-sales/src/application.rs
  - services/onion/contexts/crm-sales/src/domain.rs
  - services/onion/contexts/crm-sales/src/infrastructure.rs
  - services/onion/contexts/crm-sales/src/infrastructure/search.rs
  - services/onion/contexts/crm-sales/src/domain/search.rs
  - services/onion/contexts/crm-sales/src/infrastructure/work.rs
  - services/onion/contexts/crm-sales/src/infrastructure/deals.rs
  - services/onion/contexts/crm-sales/src/api/deals.rs
---

Conversion can link or create a company and pass contact details to customer records. To create a deal too, check its pipeline, open stage, value and owner. Leaving the amount blank or entering zero can copy the lead’s estimate into the deal. If you leave the owner blank, the deal can inherit the lead’s representative. You cannot convert a qualified lead again. Conversion links existing lead tasks without a deal to the new deal. Deleting that deal removes those tasks and returns the lead to connected status. It does not undo company or contact changes.
