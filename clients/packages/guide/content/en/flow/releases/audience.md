---
title: Client and internal notes
summary: Review the client version before sharing it.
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

Marking a task as internal saves that choice immediately. It leaves the task out of newly generated client notes, but doesn’t update the saved text. Check any lines you edited yourself, then save both versions before sharing.
