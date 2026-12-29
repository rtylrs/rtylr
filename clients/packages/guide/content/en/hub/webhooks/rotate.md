---
title: Rotate the secret
summary: Rotation replaces the secret used to sign webhook deliveries.
sources:
  - clients/app/src/features/developer/Webhooks.tsx
  - clients/app/src/shared/lib/webhookUrl.ts
  - clients/app/src/shared/hooks/queries/useWebhooks.ts
  - services/onion/contexts/hub-admin/src/developer/api.rs
  - services/onion/contexts/hub-admin/src/developer/service.rs
  - services/onion/contexts/hub-admin/src/developer/repo.rs
  - services/onion/contexts/webhooks/src/sender.rs
---

Prepare to update the receiving service before you rotate the secret. After rotation, copy the new value and replace the old one in the receiver’s configuration. A receiver that still uses the previous secret can reject deliveries signed with the new one.
