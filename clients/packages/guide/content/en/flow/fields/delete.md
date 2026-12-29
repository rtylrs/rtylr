---
title: Delete a field
summary: Keep a copy of any values you still need.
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

Deleting a field removes its saved values from tasks throughout the project. Creating another field with the same name won’t bring those values back.
