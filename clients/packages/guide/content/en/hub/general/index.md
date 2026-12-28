---
title: General settings
summary: Update the business details used across your workspace.
sections:
  - sender
  - slug
sources:
  - clients/app/src/features/settings/Settings/components/General/General.tsx
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-admin/src/config/service.rs
  - services/onion/contexts/hub-admin/src/config/repo.rs
  - services/onion/contexts/hub-business/src/api.rs
  - services/onion/contexts/hub-business/src/application.rs
  - services/onion/contexts/hub-business/src/infrastructure.rs
---

Review the business name, contact details and public menu address together. The contact address and sender address serve different purposes even if they start with the same value. Changes to the public address are submitted separately, so check both results after saving.
