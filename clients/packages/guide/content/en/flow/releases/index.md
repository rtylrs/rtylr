---
title: Project releases
summary: Find the tasks recorded against a version of your software.
sections:
  - mark
  - undo
  - audience
  - regenerate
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

Check the tasks listed under each version to see what shipped together. Recording a version here updates the project’s history. It doesn’t deploy code or send release notes to clients.
