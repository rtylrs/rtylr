---
title: Restore default
summary: Puts the app bar or the Home sidebar back in its original order and shows its hidden items again.
sources:
  - clients/app/src/features/settings/Settings/components/Account/NavigationSettings.tsx
  - clients/app/src/shell/portalLayout.ts
---

Each list has its own **Restore default** button. Use it to undo all your changes to that list. It works right away, without asking you to confirm, and the other list stays as it is.

The button is greyed out when its list is already in its original order with nothing hidden.
