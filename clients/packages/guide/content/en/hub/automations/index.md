---
title: Automations
summary: Find workflows and check whether they are active or paused.
sections:
  - delete
sources:
  - clients/app/src/features/automations/Automations.tsx
  - clients/app/src/features/automations/AutomationBuilder.tsx
  - services/onion/contexts/automations/src/api.rs
  - services/onion/contexts/automations/src/domain.rs
  - services/onion/contexts/automations/src/infrastructure.rs
  - services/onion/contexts/automations/src/infrastructure/runs.rs
---

Use the status filter to find active or paused workflows. Open a workflow to check its trigger and actions. Pause an active workflow if you want to keep its setup for later. Check the event and email content before resuming it.
