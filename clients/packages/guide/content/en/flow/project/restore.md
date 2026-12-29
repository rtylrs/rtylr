---
title: Restore a project
summary: Return this project to active work.
sources:
  - clients/app/src/modules/flow/features/projects/ProjectViewTabs.tsx
  - clients/app/src/modules/flow/features/projects/useCurrentProject.ts
  - services/onion/contexts/flow-workspaces/src/api/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/projects.rs
  - clients/app/src/modules/flow/features/projects/components/RecycleBinNotice.tsx
  - clients/app/src/modules/flow/features/projects-v2/useBin.ts
  - clients/app/src/modules/flow/shared/lib/currentUser.ts
  - services/onion/contexts/flow-workspaces/src/infrastructure/milestones.rs
---

Restoring the project sets its status to active and cancels its scheduled deletion. Check the project list after restoring it.
