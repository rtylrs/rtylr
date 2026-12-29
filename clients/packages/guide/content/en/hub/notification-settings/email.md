---
title: Email delivery
summary: Choose between regular updates and a daily summary.
sources:
  - clients/app/src/features/settings/Settings/components/Notifications/Notifications.tsx
  - clients/app/src/shared/notifications/settings/PreferenceGrid.tsx
  - clients/app/src/shared/notifications/settings/PushCard.tsx
  - clients/app/src/shared/notifications/settings/TargetingCards.tsx
  - clients/app/src/shared/hooks/queries/useNotificationPreferences.ts
  - clients/app/src/shared/hooks/queries/useNotificationTargeting.ts
  - services/onion/contexts/notifications/src/api/inbox.rs
  - services/onion/contexts/notifications/src/infrastructure/page.rs
  - services/onion/contexts/notifications/src/application/email.rs
  - services/onion/contexts/notifications/src/application.rs
  - services/onion/contexts/notifications/src/infrastructure.rs
  - services/onion/contexts/notifications/src/domain.rs
  - services/onion/contexts/notifications/src/domain/preferences.rs
  - services/onion/contexts/notifications/src/domain/schedule.rs
---

Choose **Right away** for updates as they come in. Messages can still be grouped or delayed. Choose the daily summary to collect updates. With the summary selected, choose a delivery time and check the time zone shown beside it. The event grid controls which email notifications you have enabled.
