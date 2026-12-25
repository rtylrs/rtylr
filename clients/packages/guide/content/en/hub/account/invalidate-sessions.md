---
title: Invalidate all sessions
summary: Signs you out on every device, including the one you are using.
sources:
  - clients/app/src/features/settings/Settings/components/Account/Account.tsx
  - services/onion/contexts/hub-admin/src/security/service.rs
  - services/onion/apps/api/src/auth.rs
  - clients/app/src/features/security/Security.tsx
---

This is the button in the **Security** section that ends every session of your account. rtylr first asks you to confirm. After that you are signed out everywhere, including on the device you are using, and you need to sign in again on each device.

This includes any POS register signed in with your account, and the apps you connected to it. Your data is not deleted.

This does not change your password. If someone else may know it, also set a new one with **Forgot password?** on the sign-in page.

If you use codes from an authenticator app (MFA), you must have entered one recently. Otherwise nothing is signed out and rtylr opens the **Security** page. If you only see an error message, reload the page: if a code is needed, rtylr asks you to verify. Enter a new code, then go back to the Account page and try again.
