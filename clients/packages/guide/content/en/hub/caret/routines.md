---
title: Buddy routines
summary: Manage recurring requests and check when they are due to run.
sources:
  - clients/app/src/features/caret/CaretWorkspace.tsx
  - clients/app/src/features/caret/Buddy.tsx
  - services/onion/contexts/caret/src/api.rs
  - services/onion/contexts/caret/src/application.rs
  - services/onion/contexts/caret/src/buddy_events.rs
  - services/onion/contexts/caret/src/infrastructure.rs
---

Open the routines list to check the next scheduled time when available. Pause a routine if you may need it again. Removing it deletes the saved routine, so check the name before confirming.
