---
title: Today’s presence
summary: Check the work mode or leave recorded for today.
sources:
  - clients/app/src/modules/flow/features/presence/PresenceScreen.tsx
  - services/onion/contexts/flow-workspaces/src/infrastructure/people.rs
  - services/onion/contexts/flow-workspaces/src/api.rs
---

This view uses today’s date in UTC. Approved leave takes precedence over the recorded work mode. Not started means no work mode is recorded. Check with the person before assuming they’re absent.
