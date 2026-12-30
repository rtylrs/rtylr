---
title: Disqualify a lead
summary: Record why you are setting the lead aside.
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

The record remains available with the reason. Reopening returns the lead to new status and clears the disqualification reason. If you need to keep that explanation, record it in the timeline first.
