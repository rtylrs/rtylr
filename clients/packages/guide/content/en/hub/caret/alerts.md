---
title: Support alerts
summary: These instructions apply across the business.
sources:
  - clients/app/src/features/caret/CaretWorkspace.tsx
  - clients/app/src/features/caret/Buddy.tsx
  - services/onion/contexts/caret/src/api.rs
  - services/onion/contexts/caret/src/application.rs
  - services/onion/contexts/caret/src/buddy_events.rs
  - services/onion/contexts/caret/src/infrastructure.rs
---

Describe what Buddy should watch for in new support tickets and customer messages. Alerts run under the administrator who last saved these settings. The limit of 1 to 96 runs covers all Buddy runs for the business over the past 24 hours. At the limit, Buddy skips scheduled routines until capacity is available.
