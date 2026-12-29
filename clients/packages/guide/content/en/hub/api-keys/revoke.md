---
title: Revoke a key
summary: Revoking a key can interrupt software that uses it.
sources:
  - clients/app/src/features/developer/ApiKeys.tsx
  - clients/app/src/shared/hooks/queries/useApiKeys.ts
  - services/onion/contexts/hub-admin/src/developer/api.rs
  - services/onion/contexts/hub-admin/src/developer/service.rs
  - services/onion/contexts/hub-admin/src/developer/repo.rs
---

Check the name and prefix to identify the connection before confirming. If the connection still needs access, create a replacement and update the software that uses it first. Revoking the old key does not update the credentials stored in that software.
