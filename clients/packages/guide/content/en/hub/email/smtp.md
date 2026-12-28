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

A blank port falls back to 587. Check the sender address before saving because the server form submits it along with the connection details. Saving these details does not select the SMTP provider or submit the encryption choice.
