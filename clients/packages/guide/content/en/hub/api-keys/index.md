---
title: API keys
summary: Manage keys for media access.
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
  - services/onion/contexts/cdn/src/infrastructure.rs
  - services/onion/contexts/cdn/src/application.rs
---

The upload scope also allows access to private media for this business. Only **Upload (CDN)** currently works with these keys. Give each connection a recognizable name and check its scopes before creating the key. Check the name and key prefix before revoking a key.
