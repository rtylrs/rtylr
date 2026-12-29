---
title: Field options
summary: Check where a choice is used before removing it.
sources:
  - clients/app/src/modules/flow/features/projects/ProjectSettings.tsx
  - clients/app/src/modules/flow/features/projects/components/ProjectFieldsSettings.tsx
  - clients/app/src/modules/flow/features/projects/components/FieldEditorDialog.tsx
  - clients/app/src/modules/flow/shared/components/CustomFieldInput.tsx
  - clients/app/src/modules/flow/shared/components/QuickCreate.tsx
  - services/onion/contexts/flow-workspaces/src/api/fields.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/fields.rs
  - services/onion/contexts/flow-workspaces/src/application/fields.rs
  - services/onion/contexts/flow-workspaces/src/domain/fields.rs
---

Saving without an existing option removes that choice from tasks that used it. If several choices were selected, the others remain. Rename the existing option if you only need to correct its wording.
