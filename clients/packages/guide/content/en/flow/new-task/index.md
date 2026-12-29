---
title: Create a task
summary: Choose where to put the task before filling in the details.
sections:
  - template
  - attachments
  - project
  - effort
  - cycle
  - more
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

Start with a short title. Choose a project first if you need its fields, milestones or cycles. Choose your name to take the task or select Unassigned.
