---
title: Delete a webhook
summary: Remove this event connection from your business.
sources:
  - clients/app/src/features/developer/Webhooks.tsx
  - clients/app/src/shared/lib/webhookUrl.ts
  - clients/app/src/shared/hooks/queries/useWebhooks.ts
  - services/onion/contexts/hub-admin/src/developer/api.rs
  - services/onion/contexts/hub-admin/src/developer/service.rs
  - services/onion/contexts/hub-admin/src/developer/repo.rs
  - services/onion/contexts/webhooks/src/sender.rs
---

Check the endpoint and selected event before deleting the webhook. Deleting it removes the registration for that destination. If you only need to replace the shared secret, use rotation instead so you can keep the existing endpoint and event choice.
