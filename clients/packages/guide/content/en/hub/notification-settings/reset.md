---
title: Reset personal choices
summary: Remove your event and channel overrides for this business.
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

Resetting removes your personal choices from the notification grid so the workspace defaults apply again. It does not change the defaults for other people. Email timing and quiet hours are stored separately, so review those settings separately if you want to change them too.
