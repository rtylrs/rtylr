---
title: Delete a business
summary: You must keep at least one active business that you own.
sources:
  - clients/app/src/features/settings/Settings/components/Businesses/Businesses.tsx
  - clients/app/src/features/business-switcher/BusinessSwitcher.tsx
  - services/onion/contexts/hub-business/src/api.rs
  - services/onion/contexts/hub-business/src/application.rs
  - services/onion/contexts/hub-business/src/infrastructure.rs
---

The business disappears from everyone’s list. You cannot restore it yourself. Check the business name carefully before confirming. If you choose the one you are working in, the app switches to another active business you own before requesting deletion. If you only want to work somewhere else, switch businesses instead.
