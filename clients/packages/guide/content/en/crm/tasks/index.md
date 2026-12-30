---
title: Sales follow-ups
summary: The due list combines overdue tasks and tasks due today.
sections:
  - log
  - finish
  - follow-up
  - activity-delete
  - create
  - actions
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

If you are on the representative list, the page starts with your tasks. Check the representative filter before comparing counts. Upcoming tasks have a future due date. The open list includes unfinished tasks across dates.
