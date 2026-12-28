---
title: Webhooks
summary: Send event details to another service when an order is created.
sections:
  - endpoint
  - events
  - secret
  - rotate
  - delete
sources:
  - clients/app/src/features/developer/Webhooks.tsx
  - clients/app/src/shared/lib/webhookUrl.ts
  - clients/app/src/shared/hooks/queries/useWebhooks.ts
  - services/onion/contexts/hub-admin/src/developer/api.rs
  - services/onion/contexts/hub-admin/src/developer/service.rs
  - services/onion/contexts/hub-admin/src/developer/repo.rs
  - services/onion/contexts/webhooks/src/sender.rs
---

A webhook connects an event in this business to a receiving address. Check that the address belongs to the service you want to notify and that it can process the selected event. After creating the webhook, use the returned secret to configure the receiver.
