---
title: Field type
summary: Choose the kind of value the field should hold.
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

You can’t change the type after creating the field. If you need a different type, create another field and move the information you need before removing the old one.
