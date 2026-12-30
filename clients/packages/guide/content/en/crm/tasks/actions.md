---
title: Manage a task
summary: The checkbox completes or reopens a task. Deleting takes effect immediately.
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

Completing or reopening a linked task also changes it in Work. Completing a call can record an attempt before you enter the outcome. Deleting the follow-up can also remove the linked Work task. Tasks with comments or time logs can remain in Work. A logged call stays in the timeline.
