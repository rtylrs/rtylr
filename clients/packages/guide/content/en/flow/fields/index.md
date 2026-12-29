---
title: Custom fields
summary: Collect the same kind of information on tasks in this project.
sections:
  - type
  - options
  - required
  - delete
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

Add a field when the team needs a consistent answer, such as a delivery region. Choose a list of options for a fixed set of answers. Check the type and any default before people start entering values.
