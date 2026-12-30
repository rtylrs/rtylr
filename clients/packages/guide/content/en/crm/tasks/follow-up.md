---
title: Schedule the next contact
summary: Choosing a date creates a separate follow-up task when you save the activity.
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

Check the date before saving. This task can go to the representative responsible for the lead or deal. A follow-up for a text message is a call task. A follow-up for a note is a to-do. If you only want to record what happened, leave the follow-up date unset. If the lead or deal has no representative, the task has no owner.
