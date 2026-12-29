---
title: Notification settings
summary: Choose which events reach you and how they are delivered.
sections:
  - scope
  - reset
  - email
  - quiet
  - push
  - keywords
  - people
  - muted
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

Start with the event and choose the channels you want to use. Review email timing, quiet hours and browser alerts separately. If you manage workspace settings, check which view is selected before changing a switch. Workspace defaults can affect other people.
