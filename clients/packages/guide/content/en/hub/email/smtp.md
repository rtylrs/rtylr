---
title: Custom SMTP server
summary: Saving these settings does not enable delivery through your SMTP server.
sources:
  - clients/app/src/features/settings/Settings/components/Email/Email.tsx
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-admin/src/config/service.rs
  - services/onion/contexts/hub-admin/src/config/repo.rs
  - services/onion/crates/platform/src/email/queue.rs
  - services/onion/crates/platform/src/email.rs
---

Saving these settings does not enable delivery through your SMTP server. Saved values are hidden. Enter the host and set the port, which defaults to 587. A blank username or sending address clears the saved value, so fill in the sending address in the sender section too. Leaving the password blank keeps it. The encryption choice is not submitted.
