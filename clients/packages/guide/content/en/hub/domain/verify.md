---
title: Verify ownership
summary: The TXT record lets the service check that you control the domain.
sources:
  - clients/app/src/features/settings/Settings/components/Domain/Domain.tsx
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-admin/src/config/service.rs
  - services/onion/contexts/hub-admin/src/config/repo.rs
---

Add the TXT record at your DNS provider using the exact name and value shown here. Then run verification. If verification fails, check both fields and allow time for the record to become visible before trying again. Keep the routing record separate.
