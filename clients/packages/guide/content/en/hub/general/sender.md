---
title: Sender email
summary: The sender address and the business contact address are separate settings.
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

The contact address is part of your business details. The sender address identifies the email account you want to send from. The form may start with a saved contact address. Check both fields before saving.
