---
title: Change the representative
summary: The new assignment takes effect as soon as you select it.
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

Check the lead name before selecting a representative. This changes the lead record. If the lead already has a deal, check the deal separately because its owner does not change with the lead.
