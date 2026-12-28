---
title: Sender identity
summary: The display name, sending address and reply address serve different purposes.
sources:
  - clients/app/src/features/settings/Settings/components/Email/Email.tsx
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-admin/src/config/service.rs
  - services/onion/contexts/hub-admin/src/config/repo.rs
---

Enter the name recipients should recognize and the address to send from. Use the reply address for the mailbox where you want responses to go. The sending address is required. Check that it matches the account you intend to use with your mail server.
