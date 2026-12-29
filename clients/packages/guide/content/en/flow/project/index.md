---
title: Projects in the recycle bin
summary: Restore a project you need while it is still in the bin.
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

Archiving moves a project to the recycle bin. The date shown is a reminder. It does not guarantee when the project will be deleted. If you still need the project, ask a project administrator to restore it now.
