---
title: Effort
summary: Enter the time you expect the work to take.
sources:
  - clients/app/src/modules/flow/shared/components/QuickCreate.tsx
  - clients/app/src/modules/flow/shared/components/EffortPicker.tsx
  - clients/app/src/modules/flow/shared/components/AttachmentUpload.tsx
  - clients/app/src/modules/flow/shared/lib/taskTemplates.ts
  - clients/app/src/modules/flow/shared/lib/effortPresets.ts
  - services/onion/contexts/flow-workspaces/src/api/task_create.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_create.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/fields.rs
---

The form starts at 30 minutes. Include a unit with each number. For example, 1h 30m means an hour and a half. One day counts as 8 hours, with a limit of 20 working days per task. Story points compare task sizes separately.
