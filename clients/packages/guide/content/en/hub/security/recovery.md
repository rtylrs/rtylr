---
title: Recovery codes
summary: Use one saved code when you cannot get a code from your authenticator.
sources:
  - clients/app/src/features/security/Security.tsx
  - clients/app/src/shared/hooks/queries/useSecurity.ts
  - services/onion/contexts/hub-admin/src/security/api.rs
  - services/onion/contexts/hub-admin/src/security/service.rs
  - services/onion/contexts/hub-admin/src/security/repo.rs
---

Choose an unused recovery code from the list you saved during setup. Enter it to verify your identity. Each code works once. Mark it as used in your saved copy so you can tell which codes are still available the next time you need one.
