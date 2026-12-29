---
title: Delete an automation
summary: Delete a saved workflow only if you no longer need its setup.
sources:
  - clients/app/src/features/automations/Automations.tsx
  - clients/app/src/features/automations/AutomationBuilder.tsx
  - services/onion/contexts/automations/src/api.rs
  - services/onion/contexts/automations/src/domain.rs
  - services/onion/contexts/automations/src/infrastructure.rs
  - services/onion/contexts/automations/src/infrastructure/runs.rs
---

Check the workflow name before confirming. Deleting removes the saved automation. If you want to stop an active workflow temporarily, pause it instead. You can then review its actions and resume it without rebuilding the steps from scratch.
