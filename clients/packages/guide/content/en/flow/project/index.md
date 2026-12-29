---
title: Projects in the recycle bin
summary: Check the deletion date before you rely on this project.
sections:
  - restore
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

An archived project is scheduled for deletion 30 days after it was archived. If you need to keep it, ask a project administrator to restore it before the date shown in the notice.
