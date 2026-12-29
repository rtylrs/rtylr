---
title: Sender identity
summary: The display name, sending address and reply address serve different purposes.
sources:
  - clients/app/src/features/settings/Settings/components/Email/Email.tsx
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-admin/src/config/service.rs
  - services/onion/contexts/hub-admin/src/config/repo.rs
  - services/onion/contexts/crm-campaigns/src/infrastructure.rs
  - services/onion/contexts/crm-campaigns/src/domain/delivery.rs
---

This form does not show saved values. Leaving the sender name or reply address blank clears it when you save. Enter the sending address and re-enter any details you want to keep. CRM campaigns use a fixed sending address with your sender name.
