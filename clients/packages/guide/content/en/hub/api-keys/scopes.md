---
title: Key scopes
summary: Choose the operations the connection needs.
sources:
  - clients/app/src/features/developer/ApiKeys.tsx
  - clients/app/src/shared/hooks/queries/useApiKeys.ts
  - services/onion/contexts/hub-admin/src/developer/api.rs
  - services/onion/contexts/hub-admin/src/developer/service.rs
  - services/onion/contexts/hub-admin/src/developer/repo.rs
---

The form starts with media upload selected. Clear that option if the connection does not need it, but select at least one scope. Read and write options are separate. Check the selected app and operation for every scope before creating the key, especially if the connection only needs to read records.
