---
title: Remove the custom domain
summary: Disconnect this host from the business.
sources:
  - clients/app/src/features/settings/Settings/components/Domain/Domain.tsx
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-admin/src/config/service.rs
  - services/onion/contexts/hub-admin/src/config/repo.rs
---

Check the registered host before removing the connection. If you have shared that address, give customers the standard public menu address before disconnecting it. Review your DNS records separately at your provider because removing the connection here does not edit those records.
