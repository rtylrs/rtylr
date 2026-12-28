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

Enter a recognizable sender name and the required sending address. CRM campaigns use your sender name with a fixed email address. Changing the sending address here does not change the address recipients see on those campaigns. Set the reply address to the mailbox where you want responses.
