---
title: Business verification policy
summary: This requirement applies to the business, separately from your personal setup.
sources:
  - clients/app/src/features/security/Security.tsx
  - clients/app/src/shared/hooks/queries/useSecurity.ts
  - services/onion/contexts/hub-admin/src/security/api.rs
  - services/onion/contexts/hub-admin/src/security/service.rs
  - services/onion/contexts/hub-admin/src/security/repo.rs
---

Use this setting to require two-factor authentication for the business. Changing the requirement sends the update immediately. Team members still need to set up their own authenticator. Turning off the requirement is separate from changing the authenticator on your own account.
