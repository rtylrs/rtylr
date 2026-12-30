---
title: Sales pipelines
summary: The default pipeline provides the starting set of stages.
sections:
  - stages
  - delete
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

Check which pipeline you are editing. Its stages are shared by the deals in that pipeline. Keep the closing stages separate from the steps a deal passes through while it is open.
