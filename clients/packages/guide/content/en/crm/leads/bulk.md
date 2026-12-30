---
title: Update selected leads
summary: Choosing a representative changes the assignment immediately.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/sales/data/queries.ts
  - clients/app/src/modules/crm/features/sales/data/model.ts
  - clients/app/src/modules/crm/features/sales/Leads.tsx
  - clients/app/src/modules/crm/features/sales/components/LeadFilters.tsx
  - clients/app/src/modules/crm/features/sales/components/LeadFormModal.tsx
  - clients/app/src/modules/crm/features/sales/data/leadFilters.ts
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

Select at most 1,000 leads at a time. Removing the assignment leaves the leads without a representative. Most status choices also apply immediately. Disqualification requires a reason. Converted leads keep their qualified status, even if you select them with other leads.
