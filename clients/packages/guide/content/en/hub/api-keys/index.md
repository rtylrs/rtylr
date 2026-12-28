---
title: API keys
summary: Create and revoke credentials for software that connects to this business.
sections:
  - scopes
  - copy
  - revoke
sources:
  - clients/app/src/features/developer/ApiKeys.tsx
  - clients/app/src/shared/hooks/queries/useApiKeys.ts
  - services/onion/contexts/hub-admin/src/developer/api.rs
  - services/onion/contexts/hub-admin/src/developer/service.rs
  - services/onion/contexts/hub-admin/src/developer/repo.rs
---

Give each connection a recognizable name so you can tell which software uses a key. Review the scopes before creating it. If a connection is no longer needed, check the name and key prefix carefully before revoking its key.
