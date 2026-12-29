---
title: Webhook secret
summary: The receiving service uses this value to verify signed deliveries.
sources:
  - clients/app/src/features/developer/Webhooks.tsx
  - clients/app/src/shared/lib/webhookUrl.ts
  - clients/app/src/shared/hooks/queries/useWebhooks.ts
  - services/onion/contexts/hub-admin/src/developer/api.rs
  - services/onion/contexts/hub-admin/src/developer/service.rs
  - services/onion/contexts/hub-admin/src/developer/repo.rs
  - services/onion/contexts/webhooks/src/sender.rs
---

Copy the secret while it is visible and store it with the receiving service’s webhook settings. Use it to check the signature on incoming deliveries. Keep it separate from the endpoint URL. The webhook list does not display the full secret again.
