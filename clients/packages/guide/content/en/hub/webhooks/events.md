---
title: Webhook events
summary: Choose what should cause the webhook to send a notification.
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

Select at least one event. The available event, **order_created**, is sent for new orders created at the register. It excludes orders placed through the public menu and later changes to an order.
