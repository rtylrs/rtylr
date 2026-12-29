---
title: Copy the new key
summary: The list shows a prefix instead of the full key.
sources:
  - clients/app/src/features/developer/ApiKeys.tsx
  - clients/app/src/shared/hooks/queries/useApiKeys.ts
  - services/onion/contexts/hub-admin/src/developer/api.rs
  - services/onion/contexts/hub-admin/src/developer/service.rs
  - services/onion/contexts/hub-admin/src/developer/repo.rs
---

Copy the full key from this dialog before closing it and store it in the credential store used by your integration. The prefix in the list helps you identify the key later. You cannot use the prefix in place of the full key.
