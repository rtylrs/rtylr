---
title: Email settings
summary: Saved settings do not appear on this page.
sections:
  - sender
  - smtp
sources:
  - clients/app/src/features/settings/Settings/components/Email/Email.tsx
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-admin/src/config/service.rs
  - services/onion/contexts/hub-admin/src/config/repo.rs
---

The form opens with blank fields and default values. A blank field can replace a saved value. Have the sender and server details you want to keep ready before saving either section. Both sections submit the sending address.
