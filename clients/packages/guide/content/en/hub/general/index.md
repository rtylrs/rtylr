---
title: General settings
summary: Manage your store profile and public menu address.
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
  - clients/app/src/features/business-switcher/BusinessSwitcher.tsx
---

Company name changes the store profile. The business switcher keeps its existing name. The contact and sender email addresses serve different purposes. Changes to the public menu address are submitted separately, so check both results after saving.
