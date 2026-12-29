---
title: Choose a project
summary: Check the details again after switching projects.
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

Each project has its own statuses and custom fields. Changing projects clears the milestone, cycle and story points you picked. Review the fields in the new project before saving.
