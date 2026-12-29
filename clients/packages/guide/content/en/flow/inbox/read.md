---
title: Mark all read
summary: Clear your unread count for Work in this business.
sources:
  - clients/app/src/modules/flow/features/inbox/Inbox.tsx
  - clients/app/src/modules/flow/features/inbox/useNotifications.ts
  - services/onion/contexts/flow-notifications/src/api.rs
  - services/onion/contexts/flow-notifications/src/application.rs
  - services/onion/contexts/flow-notifications/src/infrastructure.rs
  - services/onion/contexts/notifications/src/infrastructure.rs
---

This marks all your Work notifications in this business as read. It leaves other apps and other people’s inboxes alone. Finish checking anything you want to find by its unread marker first.
