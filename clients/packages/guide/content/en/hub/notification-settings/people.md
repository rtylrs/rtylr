---
title: Important people
summary: Allow selected mentions and assignments to interrupt a pause or quiet hours.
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

Choose people whose mentions and task assignments should still reach you during quiet hours or a pause. This exception applies to enabled push alerts and regular emails, outside the daily summary. Remove someone from the list to apply your usual timing to their alerts again.
