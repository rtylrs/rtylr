---
title: Skip a lead
summary: Skipping advances the queue without logging a call.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/sales/data/queries.ts
  - clients/app/src/modules/crm/features/sales/data/model.ts
  - clients/app/src/modules/crm/features/sales/CallSession.tsx
  - clients/app/src/modules/crm/features/sales/components/CallOutcomePrompt.tsx
  - clients/app/src/modules/crm/features/sales/components/CallOutcomeModal.tsx
  - clients/app/src/modules/crm/features/sales/components/Activity.tsx
  - clients/app/src/modules/crm/features/sales/data/finishedCalls.ts
  - services/onion/contexts/crm-sales/src/api.rs
  - services/onion/contexts/crm-sales/src/application.rs
  - services/onion/contexts/crm-sales/src/domain.rs
  - services/onion/contexts/crm-sales/src/infrastructure.rs
  - services/onion/contexts/crm-sales/src/api/work.rs
  - services/onion/contexts/crm-sales/src/infrastructure/work.rs
  - services/onion/contexts/crm-sales/src/infrastructure/activity.rs
  - services/onion/contexts/crm-sales/src/domain/work.rs
  - services/onion/crates/follow-ups/src/lib.rs
---

Skipping advances the queue without logging a call. If you made a call, record what happened even when nobody answered. Saving the activity advances to the next lead when there is one. You can go back if you skipped someone by mistake.
