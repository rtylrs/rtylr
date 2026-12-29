---
title: Undo a release
summary: Check the version before removing its record from Work.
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

Undo removes the release, its saved notes and its links to tasks. The tasks remain and can go into another release. If the software is already live, removing this record won’t roll it back.
