---
title: Invalidate all sessions
summary: Signs you out on every device, including this one.
sources:
  - clients/app/src/features/settings/Settings/components/Account/Account.tsx
  - services/onion/contexts/hub-admin/src/security/service.rs
---

rtylr first asks you to confirm. After that you are signed out everywhere, here too, and you need to sign in again on each device. Your data is not deleted.

This does not change your password. If someone else may know it, also set a new one with **Forgot password?** on the sign-in page.

If you use MFA codes, this works only within 5 minutes of entering a code.
