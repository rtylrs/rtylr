---
title: Route menu traffic
summary: The CNAME record points your custom host to the portal.
sources:
  - clients/app/src/features/settings/Settings/components/Domain/Domain.tsx
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-admin/src/config/service.rs
  - services/onion/contexts/hub-admin/src/config/repo.rs
---

Choose a subdomain such as menu.example.com for the CNAME.
Use the registered host and the destination shown in the routing instructions when creating a CNAME record at your DNS provider. The TXT record is used for ownership verification. It does not route visitors to your menu. Check the custom address after configuring both records.
