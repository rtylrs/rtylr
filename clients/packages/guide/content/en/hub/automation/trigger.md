---
title: Trigger
summary: The trigger determines when an active workflow can run.
sources:
  - clients/app/src/features/automations/Automations.tsx
  - clients/app/src/features/automations/AutomationBuilder.tsx
  - services/onion/contexts/automations/src/api.rs
  - services/onion/contexts/automations/src/domain.rs
  - services/onion/contexts/automations/src/infrastructure.rs
  - services/onion/contexts/automations/src/infrastructure/runs.rs
---

The new order trigger responds to order creation. Saving a new workflow leaves it paused, so review the actions first and then resume it from the list when you are ready. An existing active workflow stays active when you save edits.
