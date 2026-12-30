---
title: Delete a pipeline
summary: You cannot delete the default pipeline or one that still contains deals.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/sales/data/queries.ts
  - clients/app/src/modules/crm/features/sales/data/model.ts
  - clients/app/src/modules/crm/features/sales/Pipelines.tsx
  - clients/app/src/modules/crm/features/sales/Deals.tsx
  - services/onion/contexts/crm-sales/src/api.rs
  - services/onion/contexts/crm-sales/src/application.rs
  - services/onion/contexts/crm-sales/src/domain.rs
  - services/onion/contexts/crm-sales/src/infrastructure.rs
  - services/onion/contexts/crm-sales/src/api/pipelines.rs
  - services/onion/contexts/crm-sales/src/domain/pipelines.rs
  - services/onion/contexts/crm-sales/src/infrastructure/pipelines.rs
  - services/onion/contexts/crm-sales/src/infrastructure/deals.rs
---

You cannot delete the default pipeline or one that still contains deals. Check for closed deals as well as open ones before confirming. Deleting an empty pipeline also removes its stages. There is no undo here.
