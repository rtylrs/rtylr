---
title: Pause alerts
summary: Take a break from email and push alerts while notifications collect in the bell.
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

Choose when alerts should resume or resume them early from the pause control. Important people can be exceptions. To move just one notification out of the way, snooze it instead. To stop updates about a particular subject, use the mute option where available.
