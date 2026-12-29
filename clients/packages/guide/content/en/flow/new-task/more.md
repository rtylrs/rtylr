---
title: Create several tasks
summary: Review the details that carry over to the next task.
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

Select Create more. After a successful save and upload, the next form keeps choices such as the project, type and due date. The title, files and points clear. Custom fields return to their defaults. A description you typed clears, but an untouched template stays.
