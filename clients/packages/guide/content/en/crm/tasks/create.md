---
title: Add a sales task
summary: Choose the type and due date for this lead or deal.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/sales/data/queries.ts
  - clients/app/src/modules/crm/features/sales/data/model.ts
  - clients/app/src/modules/crm/features/sales/Tasks.tsx
  - clients/app/src/modules/crm/features/sales/components/Activity.tsx
  - clients/app/src/modules/crm/features/sales/components/CallOutcomeModal.tsx
  - clients/app/src/modules/crm/features/sales/data/finishedCalls.ts
  - services/onion/contexts/crm-sales/src/api.rs
  - services/onion/contexts/crm-sales/src/application.rs
  - services/onion/contexts/crm-sales/src/domain.rs
  - services/onion/contexts/crm-sales/src/infrastructure.rs
  - services/onion/contexts/crm-sales/src/api/work.rs
  - services/onion/contexts/crm-sales/src/domain/work.rs
  - services/onion/contexts/crm-sales/src/infrastructure/work.rs
  - services/onion/crates/follow-ups/src/lib.rs
  - services/onion/crates/follow-ups/src/work.rs
---

The date starts as tomorrow. Tasks created here are assigned to you. Use a call task when you want to record an outcome on completion. The new task is linked to Work. Adding it does not contact the customer.
