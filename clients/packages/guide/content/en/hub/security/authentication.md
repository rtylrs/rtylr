---
title: Set up an authenticator
summary: Pair an authenticator app with your account and confirm it with a code.
sources:
  - clients/app/src/features/security/Security.tsx
  - clients/app/src/shared/hooks/queries/useSecurity.ts
  - services/onion/contexts/hub-admin/src/security/api.rs
  - services/onion/contexts/hub-admin/src/security/service.rs
  - services/onion/contexts/hub-admin/src/security/repo.rs
---

Open your authenticator app and scan the QR code shown during setup. Enter the six-digit code the app generates to finish pairing it. Save your recovery codes somewhere safe. If the business requires two-factor authentication, you cannot turn it off here.
