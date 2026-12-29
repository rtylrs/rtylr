---
title: Notifications
summary: Separate messages you have seen from work that still needs attention.
sections:
  - pause
  - read
  - selection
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

Reading a notification changes its unread status. An item that needs action can still need your attention after you read it. Open **Needs you** to find them. **Done** shows requests marked complete in the last 30 days.
