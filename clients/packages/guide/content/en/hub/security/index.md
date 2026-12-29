---
title: Security
summary: Manage sign-in verification and sessions for your account.
sections:
  - authentication
  - organization
  - recovery
  - sessions
sources:
  - clients/app/src/features/security/Security.tsx
  - clients/app/src/shared/hooks/queries/useSecurity.ts
  - services/onion/contexts/hub-admin/src/security/api.rs
  - services/onion/contexts/hub-admin/src/security/service.rs
  - services/onion/contexts/hub-admin/src/security/repo.rs
---

Check whether two-factor authentication is set up for your account. Use an authenticator app to complete setup or verify your identity for account actions. If you also manage the business policy, check that setting separately. It determines whether the business requires a second factor.
