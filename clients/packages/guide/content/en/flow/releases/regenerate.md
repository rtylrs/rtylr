---
title: Regenerate notes
summary: Keep a copy of edits you want to reuse.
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

You can generate notes in English or Arabic. Changing the language or regenerating the notes rebuilds both versions from the tasks. If you confirm replacement, your edits in both versions are lost from the draft, even if you were only looking at one.
