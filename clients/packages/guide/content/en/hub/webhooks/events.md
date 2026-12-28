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
---

Select at least one event before creating the webhook. The event available in this form is **order_created**, which refers to a new order. Choose it if the receiving service needs to react to order creation. It does not represent later changes to that order.
