---
title: Login history
summary: A list of sign-ins to your account made with your email and password.
sources:
  - clients/app/src/features/settings/Settings/components/Account/Account.tsx
  - services/onion/contexts/identity/src/api/auth.rs
---

The newest sign-ins to your account come first, 20 to a page. Each row shows the email used, the device and browser, the sign-in method, the network address (IP), the status and the time. On a computer, hold the pointer over the time to see the exact date.

Only successful sign-ins with an email and password are listed. Signing in with Google and failed attempts do not appear, so if you always use Google this list stays empty. When the list is empty or could not be loaded, **Refresh** checks again for sign-ins.

If you do not recognise a sign-in, end all your sessions in the Security section above, then set a new password with **Forgot password?** on the sign-in page.
