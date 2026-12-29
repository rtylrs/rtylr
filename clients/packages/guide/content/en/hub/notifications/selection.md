---
title: Selected notifications
summary: Select all includes the rows currently loaded in this view.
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

Check the count before applying an action. Each action processes only the first 200 notifications, and a grouped row can represent several. You can mark selected items read or unread. Outside the completed view, you can also snooze items or mark requests for action as done. Changing filters clears the selection.
