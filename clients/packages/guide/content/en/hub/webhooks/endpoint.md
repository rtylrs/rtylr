---
title: Endpoint URL
summary: Use the receiving service’s direct HTTPS address.
sources:
  - clients/app/src/features/developer/Webhooks.tsx
  - clients/app/src/shared/lib/webhookUrl.ts
  - clients/app/src/shared/hooks/queries/useWebhooks.ts
  - services/onion/contexts/hub-admin/src/developer/api.rs
  - services/onion/contexts/hub-admin/src/developer/service.rs
  - services/onion/contexts/hub-admin/src/developer/repo.rs
  - services/onion/contexts/webhooks/src/sender.rs
---

Enter the full public HTTPS address, including the path. HTTP sends order details without encryption. The webhook does not follow redirects, so enter the final address. Check the destination and leave usernames and passwords out of the URL.
