---
title: Email settings
summary: Review your sender details and optional outgoing mail server.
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

Start with the identity you want recipients to see. If you use your own mail server, check its settings separately. The server form uses the sender address too, so review that address before saving either section.
