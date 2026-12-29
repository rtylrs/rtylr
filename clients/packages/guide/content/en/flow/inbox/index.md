---
title: Work inbox
summary: Catch up on notifications about your work.
sections:
  - read
sources:
  - clients/app/src/modules/flow/features/inbox/Inbox.tsx
  - clients/app/src/modules/flow/features/inbox/useNotifications.ts
  - services/onion/contexts/flow-notifications/src/api.rs
  - services/onion/contexts/flow-notifications/src/application.rs
  - services/onion/contexts/flow-notifications/src/infrastructure.rs
  - services/onion/contexts/notifications/src/infrastructure.rs
---

Choose a notification about a task to open its details without leaving the inbox. The unread count tells you how many notifications you still have to review, even when several refer to the same task.
