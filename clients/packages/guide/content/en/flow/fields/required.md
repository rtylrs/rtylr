---
title: Required fields
summary: Decide what happens when someone leaves the field blank.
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

A new task needs a value for a required field. If you supply a default, it can fill the field when no value is given. Choose a default only if it makes sense for new tasks across the project.
