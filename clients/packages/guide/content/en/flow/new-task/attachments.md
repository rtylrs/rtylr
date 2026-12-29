---
title: Files on a new task
summary: Check the upload result before trying again.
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

Work saves the task first, then uploads the files one by one. If a file fails, the task still exists. Open that task and check its attachments before adding the missing file again.
