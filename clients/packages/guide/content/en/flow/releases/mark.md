---
title: Record a release
summary: Choose the tasks that actually shipped in this version.
sources:
  - clients/app/src/modules/flow/features/projects/ProjectViewTabs.tsx
  - clients/app/src/modules/flow/features/projects/useCurrentProject.ts
  - services/onion/contexts/flow-workspaces/src/api/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/projects.rs
  - clients/app/src/modules/flow/features/projects/ProjectReleases.tsx
  - clients/app/src/modules/flow/features/projects/useReleases.ts
  - clients/app/src/modules/flow/features/projects/releases/MarkReleasedDialog.tsx
  - clients/app/src/modules/flow/features/projects/releases/ChangelogDialog.tsx
  - clients/app/src/modules/flow/features/projects/releases/changelog.ts
  - services/onion/contexts/flow-workspaces/src/api/releases.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/releases.rs
  - services/onion/contexts/flow-workspaces/src/domain/releases.rs
---

Enter a version of up to 100 characters and select up to 500 tasks. Completed tasks appear first, but unfinished work can appear too. The list excludes cancelled, archived and previously released tasks.
