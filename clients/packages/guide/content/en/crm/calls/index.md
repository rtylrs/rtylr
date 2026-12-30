---
title: Call session
summary: The queue starts with leads from your filtered list.
sections:
  - outcome
  - skip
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

Check the contact details and previous attempts before calling. Moving back shows the previous lead without reversing anything you logged. Reaching the last lead does not mean every call was made.
