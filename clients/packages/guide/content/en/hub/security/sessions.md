---
title: Sign out of all sessions
summary: This includes the session you are using now.
sources:
  - clients/app/src/features/security/Security.tsx
  - clients/app/src/shared/hooks/queries/useSecurity.ts
  - services/onion/contexts/hub-admin/src/security/api.rs
  - services/onion/contexts/hub-admin/src/security/service.rs
  - services/onion/contexts/hub-admin/src/security/repo.rs
---

Use this action when you need to end access on every device signed in to your account. Save unfinished work first and be ready to sign in again on this device. You may need to verify your identity before the request succeeds.
