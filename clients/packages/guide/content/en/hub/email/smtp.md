---
title: Custom SMTP server
summary: SMTP settings tell the app how to connect to your outgoing mail server.
sources:
  - clients/app/src/features/settings/Settings/components/Email/Email.tsx
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-admin/src/config/service.rs
  - services/onion/contexts/hub-admin/src/config/repo.rs
---

Use the host, port and credentials from your mail provider. A blank port falls back to 587. Check the sender address before saving because the server form submits it along with the connection details. Saving these details does not select the SMTP provider or submit the encryption choice.
