---
title: Endpoint URL
summary: Enter the public address that will receive the event.
sources:
  - clients/app/src/features/developer/Webhooks.tsx
  - clients/app/src/shared/lib/webhookUrl.ts
  - clients/app/src/shared/hooks/queries/useWebhooks.ts
  - services/onion/contexts/hub-admin/src/developer/api.rs
  - services/onion/contexts/hub-admin/src/developer/service.rs
  - services/onion/contexts/hub-admin/src/developer/repo.rs
  - services/onion/contexts/webhooks/src/sender.rs
---

Use the complete HTTP or HTTPS address provided by the receiving service, including its path. The host must be public. Leave usernames and passwords out of the URL. Check the destination carefully because the service at that address will receive event details.
