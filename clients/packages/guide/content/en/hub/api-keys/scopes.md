---
title: Key scopes
summary: Check what the key can access.
sources:
  - clients/app/src/features/developer/ApiKeys.tsx
  - clients/app/src/shared/hooks/queries/useApiKeys.ts
  - services/onion/contexts/hub-admin/src/developer/api.rs
  - services/onion/contexts/hub-admin/src/developer/service.rs
  - services/onion/contexts/hub-admin/src/developer/repo.rs
  - services/onion/contexts/cdn/src/infrastructure.rs
  - services/onion/contexts/cdn/src/application.rs
---

**Upload (CDN)** is the only supported scope. A key with this scope can upload files and read private media belonging to this business. **Upload (CDN)** is selected by default. Clear it if the connection should not upload files. The form requires at least one scope. Selecting read or write scopes does not currently give the key access to app records. Check every selection before creating a key.
