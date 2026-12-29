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
  - services/onion/contexts/crm-campaigns/src/domain/delivery.rs
---

The contact email is part of your store profile. The test email uses the sender address. Changing it here does not set the sending address for CRM campaigns. The form can start with the contact address in both fields, so check them separately.
