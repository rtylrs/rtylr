---
title: Mark all as read
summary: This applies to your notifications across apps in the current business.
sources:
  - clients/app/src/features/notifications/Notifications.tsx
  - clients/app/src/features/notifications/views.ts
  - clients/app/src/shared/notifications/NotificationList.tsx
  - clients/app/src/shared/notifications/PauseControl.tsx
  - clients/app/src/shared/hooks/queries/useNotifications.ts
  - services/onion/contexts/notifications/src/api/inbox.rs
  - services/onion/contexts/notifications/src/infrastructure/page.rs
  - services/onion/contexts/notifications/src/application/email.rs
  - services/onion/contexts/notifications/src/application.rs
  - services/onion/contexts/notifications/src/infrastructure.rs
  - services/onion/contexts/notifications/src/domain.rs
  - services/onion/contexts/notifications/src/domain/preferences.rs
  - services/onion/contexts/notifications/src/domain/schedule.rs
---

Even when you filter the list, this action marks all your notifications in this business as read. It does not mark work as completed. Use individual actions for a few items. On a computer you can also select several rows.
