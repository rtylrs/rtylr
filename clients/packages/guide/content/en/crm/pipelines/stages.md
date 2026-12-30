---
title: Edit stages
summary: Keep at least one open stage and move deals out of a stage before removing it.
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

Keep at least one open stage and move deals out of a stage before removing it. Order open stages from first contact to the last step before closing. The first is the starting point for deals without a stage selection. An open stage’s probability is a percentage from 0 to 100 used for weighted value. Setting it to 100 does not mark the deal as won.
