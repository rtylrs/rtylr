---
title: Webhooks
summary: Notify another service when an order is created at the register.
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
  - services/onion/contexts/pos-orders/src/infrastructure/create.rs
  - services/onion/contexts/pos-orders/src/infrastructure/checkout.rs
  - services/onion/contexts/webhooks/src/lib.rs
---

Notify another service when an order is created at the register. Public menu orders do not send this notification. A webhook connects an event in this business to a receiving address. Check that the address belongs to the service you want to notify and that it can process the selected event. After creating the webhook, use the returned secret to configure the receiver.
