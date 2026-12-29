---
title: Automation builder
summary: Choose the event that starts the workflow and the actions that follow.
sections:
  - trigger
  - actions
sources:
  - clients/app/src/features/automations/Automations.tsx
  - clients/app/src/features/automations/AutomationBuilder.tsx
  - services/onion/contexts/automations/src/api.rs
  - services/onion/contexts/automations/src/domain.rs
  - services/onion/contexts/automations/src/infrastructure.rs
  - services/onion/contexts/automations/src/infrastructure/runs.rs
---

Name the workflow so you can recognize it in the list. Review the trigger, add at least one action and complete the required fields. A new workflow starts paused. Editing an existing workflow preserves its current status, so check that status before saving.
