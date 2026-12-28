---
title: Browser alerts
summary: Push alerts depend on the browser you are using.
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
  - clients/app/src/shared/notifications/push.ts
---

On iPhone or iPad, choose **Share** then **Add to Home Screen**. Open RTYLR from its icon before enabling alerts. Enable alerts here and allow notifications when your browser asks. If permission is blocked, review the site permissions in this browser. If the browser does not support push, use another supported browser. Check your event choices separately to choose which alerts you want.
